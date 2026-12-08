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
    private final JSONObject pinned;
    private AudioTrack output;
    private int rate, channels;
    private long length, origin, submitted, playbackEpoch, previousHead;
    private long rangeStart,rangeEnd;
    private short[] pendingSamples;
    private short[] loopSamples;
    private String sourceObject,sourceRevision;
    private int pendingOffset;
    private boolean checked;
    private boolean finished;
    AudioTransport(NativePackage file) { this(file,null); }
    AudioTransport(NativePackage file,JSONObject pinned) { this.file=file;this.pinned=pinned; }
    private String window(long start,int frames) throws Exception {
        if(pinned==null)return file.request("{\"method\":\"audio\",\"start\":"+start+",\"frames\":"+frames+"}");
        JSONObject request=new JSONObject().put("method","audio").put("object",pinned.getString("object"))
            .put("namespace",pinned.getString("namespace")).put("revision",pinned.getString("revision"))
            .put("expected",pinned.getString("revision")).put("start",start).put("frames",frames);
        for(String k:new String[]{"outputView","hostView"})if(pinned.has(k))request.put(k,pinned.get(k));
        String raw=file.request(request.toString());JSONObject packet=new JSONObject(raw);
        if(!pinned.getString("object").equals(packet.getString("object"))||!pinned.getString("revision").equals(packet.getString("revision")))
            throw new IOException("E_INTEGRITY: retained audio source identity changed");
        return raw;
    }
    private short[] decode(JSONObject packet,long start,int frames)throws Exception{
        if(packet.getInt("sampleRate")!=rate||packet.getInt("channels")!=channels||packet.getLong("lengthFrames")!=length||
            packet.getLong("start")!=start||packet.getInt("frames")!=frames||!sourceObject.equals(packet.getString("object"))||!sourceRevision.equals(packet.getString("revision")))
            throw new IOException("E_INTEGRITY: exact native audio window changed");
        JSONArray values=packet.getJSONArray("samples");if(values.length()!=Math.multiplyExact(frames,channels))throw new IOException("E_INTEGRITY: native audio window extent");
        short[] result=new short[values.length()];for(int i=0;i<result.length;i++){int sample=values.getInt(i);if(sample<Short.MIN_VALUE||sample>Short.MAX_VALUE)throw new IOException("E_INTEGRITY: PCM transport sample range");result[i]=(short)sample;}return result;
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
                .put("rangeStartFrame",rangeStart).put("rangeEndFrame",rangeEnd)
                .put("playState",output.getPlayState()).put("underrunCount",output.getUnderrunCount());
        }
        return value;
    }
    int advance(int tick,boolean playing,boolean loop) throws Exception {return advance(tick,playing,loop,(long)tick*50);}
    int advance(int tick,boolean playing,boolean loop,long timeMs) throws Exception {
        return advance(tick,playing,loop,timeMs,null);
    }
    private long position(long frame,boolean loop){return loop?rangeStart+Math.floorMod(frame-rangeStart,rangeEnd-rangeStart):frame;}
    int advance(int tick,boolean playing,boolean loop,long timeMs,JSONObject range) throws Exception {
        if(!playing){close();return tick;}
        if(!checked){
            checked=true;
            String descriptor=window(0,0);
            if(!"null".equals(descriptor)){
                JSONObject m=new JSONObject(descriptor);
                rate=m.getInt("sampleRate");channels=m.getInt("channels");length=m.getLong("lengthFrames");
                sourceObject=m.getString("object");sourceRevision=m.getString("revision");
                if(length<=0||channels<1||channels>8)throw new IOException("E_CAPABILITY: Android conventional PCM playback");
                rangeStart=0;rangeEnd=length;
                if(range!=null&&m.getString("object").equals(range.optString("object"))){
                    if(range.getInt("sampleRate")!=rate||!m.getString("revision").equals(range.getString("revision")))throw new IOException("E_STALE: exact phrase loop source clock");
                    rangeStart=range.getLong("startFrame");rangeEnd=range.getLong("endFrame");
                    if(rangeStart<0||rangeStart>=rangeEnd||rangeEnd>length)throw new IOException("E_RANGE: actual phrase loop interval");
                }
                // A short exact phrase repeats from one verified bounded
                // PCM window. Requerying a one-sample loop once per UI frame
                // would otherwise create gaps unrelated to the source.
                if(loop&&rangeEnd-rangeStart<=32768){int frames=Math.toIntExact(rangeEnd-rangeStart);loopSamples=decode(new JSONObject(window(rangeStart,frames)),rangeStart,frames);}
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
                long requested=Math.multiplyExact(timeMs,rate)/1000;
                // A phrase request names an exact first sample; converting
                // it through milliseconds may round immediately before it.
                origin=requested<rangeStart||requested>=rangeEnd?rangeStart:requested;submitted=origin;output.play();
            }
        }
        if(output==null)return tick;
        long head=Integer.toUnsignedLong(output.getPlaybackHeadPosition());
        if(head<previousHead)playbackEpoch+=1L<<32;
        previousHead=head;
        long played=origin+playbackEpoch+head;
        if(!loop&&played>=rangeEnd){finished=true;output.pause();return (int)(rangeEnd*20/rate);}
        for(int pump=0;pump<4&&submitted-played<rate/6;pump++){
        if(pendingSamples==null){
            long start=position(submitted,loop);
            if(start>=rangeEnd)return (int)(position(played,loop)*20/rate);
            int n=(int)Math.min(32768,Math.max(1,rate/5));
            if(loopSamples!=null){pendingSamples=new short[Math.multiplyExact(n,channels)];long frame=start-rangeStart;
                for(int at=0;at<n;at++){int offset=Math.toIntExact((frame+at)%(rangeEnd-rangeStart))*channels;System.arraycopy(loopSamples,offset,pendingSamples,at*channels,channels);}
            }else{n=(int)Math.min(n,rangeEnd-start);pendingSamples=decode(new JSONObject(window(start,n)),start,n);}pendingOffset=0;
        }
        if(pendingSamples!=null){
            int accepted=output.write(pendingSamples,pendingOffset,pendingSamples.length-pendingOffset,AudioTrack.WRITE_NON_BLOCKING);
            if(accepted<0)throw new IOException("E_MEDIA: AudioTrack write "+accepted);
            if(accepted==0)break;
            int completeBefore=pendingOffset/channels;
            pendingOffset+=accepted;
            submitted+=pendingOffset/channels-completeBefore;
            if(pendingOffset==pendingSamples.length){pendingSamples=null;pendingOffset=0;}
        }
        }
        return (int)(position(played,loop)*20/rate);
    }
    @Override public void close(){checked=false;finished=false;pendingSamples=null;loopSamples=null;pendingOffset=0;playbackEpoch=0;previousHead=0;if(output!=null){output.release();output=null;}}
}
