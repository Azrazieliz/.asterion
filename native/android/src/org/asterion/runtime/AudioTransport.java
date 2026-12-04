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
    private long length, origin, submitted;
    private boolean checked;
    AudioTransport(NativePackage file) { this.file=file; }
    private String window(long start,int frames) throws IOException {
        return file.request("{\"method\":\"audio\",\"start\":"+start+",\"frames\":"+frames+"}");
    }
    int advance(int tick,boolean playing) throws Exception {
        if(!playing){close();return tick;}
        if(!checked){
            checked=true;
            String descriptor=window(0,0);
            if(!"null".equals(descriptor)){
                JSONObject m=new JSONObject(descriptor);
                rate=m.getInt("sampleRate");channels=m.getInt("channels");length=m.getLong("lengthFrames");
                if(length<=0||channels<1||channels>2)throw new IOException("E_CAPABILITY: Android mono/stereo PCM playback");
                int layout=channels==1?AudioFormat.CHANNEL_OUT_MONO:AudioFormat.CHANNEL_OUT_STEREO;
                int minimum=AudioTrack.getMinBufferSize(rate,layout,AudioFormat.ENCODING_PCM_16BIT);
                if(minimum<=0)throw new IOException("E_CAPABILITY: audio device format");
                AudioFormat format=new AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_16BIT).setSampleRate(rate).setChannelMask(layout).build();
                AudioAttributes attributes=new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build();
                output=new AudioTrack(attributes,format,Math.max(minimum,rate*channels/2),AudioTrack.MODE_STREAM,AudioManager.AUDIO_SESSION_ID_GENERATE);
                if(output.getState()!=AudioTrack.STATE_INITIALIZED){close();throw new IOException("E_CAPABILITY: audio device");}
                origin=((long)tick*rate/20)%length;submitted=origin;output.play();
            }
        }
        if(output==null)return tick;
        long played=origin+Integer.toUnsignedLong(output.getPlaybackHeadPosition());
        if(submitted-played<rate/6){
            long start=submitted%length;
            int n=(int)Math.min(Math.min(32768,Math.max(1,rate/5)),length-start);
            JSONArray values=new JSONObject(window(start,n)).getJSONArray("samples");
            short[] samples=new short[values.length()];
            for(int i=0;i<samples.length;i++)samples[i]=(short)values.getInt(i);
            int accepted=output.write(samples,0,samples.length,AudioTrack.WRITE_NON_BLOCKING);
            if(accepted<0)throw new IOException("E_MEDIA: AudioTrack write "+accepted);
            submitted+=accepted/channels;
        }
        return (int)((played%length)*20/rate);
    }
    @Override public void close(){checked=false;if(output!=null){output.release();output=null;}}
}
