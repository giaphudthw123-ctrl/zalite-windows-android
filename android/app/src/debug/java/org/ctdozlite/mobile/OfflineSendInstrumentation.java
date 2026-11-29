package org.ctdozlite.mobile;

import android.app.*;
import android.content.Intent;
import android.os.Bundle;
import org.json.JSONObject;
import java.lang.reflect.Method;
import java.security.MessageDigest;
import java.io.ByteArrayOutputStream;

/** Debug-only probe: never confirms a send, restores credentials, or creates a network fixture. */
public final class OfflineSendInstrumentation extends Instrumentation {
    @Override public void onCreate(Bundle arguments){super.onCreate(arguments);start();}
    @Override public void onStart() {
        Bundle result=new Bundle();Activity activity=null;
        try {
            activity=startActivitySync(new Intent(getTargetContext(),MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            Method state=MainActivity.class.getDeclaredMethod("nativeAuthLocalState");state.setAccessible(true);
            if(!new JSONObject((String)state.invoke(activity)).optString("phase").equals("unavailable"))throw new IllegalStateException("Probe requires logged-out test app");
            Method prepare=MainActivity.class.getDeclaredMethod("nativePreparePhoto",String.class,String.class,boolean.class,String.class,String.class,byte[].class);prepare.setAccessible(true);
            byte[] fixture=android.util.Base64.decode("R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw==",android.util.Base64.DEFAULT);StringBuilder digest=new StringBuilder();for(byte value:MessageDigest.getInstance("SHA-256").digest(fixture))digest.append(String.format(java.util.Locale.ROOT,"%02x",value&255));
            JSONObject absent=new JSONObject((String)prepare.invoke(activity,"100","200",false,"fixture",digest.toString(),fixture));
            if(!absent.optString("phase").equals("requires_login"))throw new IllegalStateException("Unauthenticated photo preparation was not refused");
            JSONObject large=new JSONObject((String)prepare.invoke(activity,"100","200",false,"fixture",digest.toString(),new byte[8*1024*1024+1]));
            if(!large.optString("phase").equals("error"))throw new IllegalStateException("JNI compressed-size limit not enforced");
            Method dimensions=MainActivity.class.getDeclaredMethod("nativeGifDimensions",byte[].class);dimensions.setAccessible(true);
            if((Long)dimensions.invoke(activity,(Object)fixture)==0)throw new IllegalStateException("Valid GIF preflight refused");
            ByteArrayOutputStream bomb=new ByteArrayOutputStream();bomb.write(new byte[]{'G','I','F','8','9','a',1,0,1,0,(byte)0x80,0,0,0,0,0,(byte)255,(byte)255,(byte)255});
            for(int frame=0;frame<301;frame++)bomb.write(new byte[]{0x2c,0,0,0,0,1,0,1,0,0,2,2,0x44,1,0});bomb.write(0x3b);
            if((Long)dimensions.invoke(activity,(Object)bomb.toByteArray())!=0)throw new IllegalStateException("Excessive GIF frames accepted");
            if((Long)dimensions.invoke(activity,(Object)java.util.Arrays.copyOf(fixture,fixture.length-1))!=0)throw new IllegalStateException("Truncated GIF accepted");
            if((Long)dimensions.invoke(activity,(Object)new byte[8*1024*1024+1])!=0)throw new IllegalStateException("Preview JNI size gate missing");
            if(!new JSONObject((String)state.invoke(activity)).optString("phase").equals("unavailable"))throw new IllegalStateException("Probe changed auth state");
            result.putString("stream","PASS: logged-out photo gate, preview JNI valid/truncated/301-frame/oversize preflight; no confirm invoked.");finish(Activity.RESULT_OK,result);
        }catch(Exception error){result.putString("stream","FAIL: offline JNI probe ("+error.getClass().getSimpleName()+")");finish(Activity.RESULT_CANCELED,result);}
    }
}
