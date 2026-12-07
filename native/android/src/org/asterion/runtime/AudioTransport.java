package org.asterion.runtime;

import android.media.AudioAttributes;
import android.media.AudioFormat;
import android.media.AudioManager;
import android.media.AudioTrack;
import java.io.IOException;
import org.json.JSONArray;
import org.json.JSONObject;

/** Streams verified PCM windows. The device playback head supplies the synchronized visual clock. */
final class AudioTransport implements AutoCloseable {
    private final NativePackage file;
    private AudioTrack output;
    private int rate, channels;
    private long length, origin, submitted, playbackEpoch, previousHead;
    private short[] pendingSamples;
    private int pendingOffset;
    private boolean checked;
    private boolean finished;
    AudioTransport(NativePackage file) { this.file=file; }
    private String window(long start,int frames) throws IOException {
        return file.request("{\"method\":\"audio\",\"start\":"+start+",\"frames\":"+frames+"}");
    }
    int advance(int tick,boolean playing) throws Exception {return advance(tick,playing,true);}
    boolean finished(){return finished;}
    /** Read on the owning media worker; these are actual device counters,
     * not a perceptual, acoustic-loopback or audible-quality judgment. */
    JSONObject observation() throws Exception {
        JSONObject value=new JSONObject().put("scope","actual Android AudioTrack submission/playback counters")
            .put("active",output!=null).put("finished",finished).put("audibleQualityObserved",false);
        if(output!=null){
            long head=Integer.toUnsignedLong(output.getPlaybackHeadPosition());
            long epoch=playbackEpoch+(head<previousHead?(1L<<32):0);
            value.put("sampleRate",rate).put("channels",channels).put("lengthFrames",length)
                .put("originFrame",origin).put("submittedFrames",submitted-origin).put("playbackHeadFrames",epoch+head)
                .put("playState",output.getPlayState()).put("underrunCount",output.getUnderrunCount());
        }
        return value;
    }
    int advance(int tick,boolean playing,boolean loop) throws Exception {return advance(tick,playing,loop,(long)tick*50);}
    int advance(int tick,boolean playing,boolean loop,long timeMs) throws Exception {
        if(!playing){close();return tick;}
        if(!checked){
            checked=true;
            String descriptor=window(0,0);
            if(!"null".equals(descriptor)){
                JSONObject m=new JSONObject(descriptor);
                rate=m.getInt("sampleRate");channels=m.getInt("channels");length=m.getLong("lengthFrames");
                if(length<=0||channels<1||channels>8)throw new IOException("E_CAPABILITY: Android conventional PCM playback");
                int[] masks={0x4,0x3,0x7,0x33,0x37,0x3f,0x70f,0x63f};
                int mask=m.getInt("channelMask");
                if(mask!=masks[channels-1])throw new IOException("E_INTEGRITY: unsupported or ambiguous speaker layout");
                // Android positional speaker bits are WAVE bits shifted by two.
                // Do not reduce a multichannel source to stereo on rejection.
                int layout=channels==1?AudioFormat.CHANNEL_OUT_MONO:mask<<2;
                int minimum=AudioTrack.getMinBufferSize(rate,layout,AudioFormat.ENCODING_PCM_16BIT);
                if(minimum<=0)throw new IOException("E_CAPABILITY: device does not support the declared "+channels+"-channel PCM layout");
                AudioFormat format=new AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_16BIT).setSampleRate(rate).setChannelMask(layout).build();
                AudioAttributes attributes=new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build();
                output=new AudioTrack(attributes,format,Math.max(minimum,rate*channels/2),AudioTrack.MODE_STREAM,AudioManager.AUDIO_SESSION_ID_GENERATE);
                if(output.getState()!=AudioTrack.STATE_INITIALIZED){close();throw new IOException("E_CAPABILITY: audio device");}
                long requested=timeMs*rate/1000;
                origin=loop?requested%length:Math.min(requested,length);submitted=origin;output.play();
            }
        }
        if(output==null)return tick;
        long head=Integer.toUnsignedLong(output.getPlaybackHeadPosition());
        if(head<previousHead)playbackEpoch+=1L<<32;
        previousHead=head;
        long played=origin+playbackEpoch+head;
        if(!loop&&played>=length){finished=true;output.pause();return (int)(length*20/rate);}
        if(pendingSamples==null&&submitted-played<rate/6){
            long start=loop?submitted%length:submitted;
            if(start>=length)return (int)(played*20/rate);
            int n=(int)Math.min(Math.min(32768,Math.max(1,rate/5)),length-start);
            JSONObject packet=new JSONObject(window(start,n));
            if(packet.getInt("sampleRate")!=rate||packet.getInt("channels")!=channels||packet.getLong("lengthFrames")!=length||
                packet.getLong("start")!=start||packet.getInt("frames")!=n)
                throw new IOException("E_INTEGRITY: native audio window changed");
            JSONArray values=packet.getJSONArray("samples");
            if(values.length()!=n*channels)throw new IOException("E_INTEGRITY: native audio window extent");
            pendingSamples=new short[values.length()];pendingOffset=0;
            for(int i=0;i<pendingSamples.length;i++)pendingSamples[i]=(short)values.getInt(i);
        }
        if(pendingSamples!=null){
            int accepted=output.write(pendingSamples,pendingOffset,pendingSamples.length-pendingOffset,AudioTrack.WRITE_NON_BLOCKING);
            if(accepted<0)throw new IOException("E_MEDIA: AudioTrack write "+accepted);
            int completeBefore=pendingOffset/channels;
            pendingOffset+=accepted;
            submitted+=pendingOffset/channels-completeBefore;
            if(pendingOffset==pendingSamples.length){pendingSamples=null;pendingOffset=0;}
        }
        return (int)((loop?played%length:played)*20/rate);
    }
    @Override public void close(){checked=false;finished=false;pendingSamples=null;pendingOffset=0;playbackEpoch=0;previousHead=0;if(output!=null){output.release();output=null;}}
}
