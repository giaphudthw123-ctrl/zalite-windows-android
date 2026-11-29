package org.ctdozlite.mobile;

import android.app.*;
import android.content.Intent;
import android.os.Bundle;
import org.json.JSONObject;
import java.lang.reflect.Method;
import java.security.MessageDigest;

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
            if(!new JSONObject((String)state.invoke(activity)).optString("phase").equals("unavailable"))throw new IllegalStateException("Probe changed auth state");
            result.putString("stream","PASS: photo JNI requires login, rejects >8MiB, keeps logged-out owner; no confirm invoked.");finish(Activity.RESULT_OK,result);
        }catch(Exception error){result.putString("stream","FAIL: offline JNI probe ("+error.getClass().getSimpleName()+")");finish(Activity.RESULT_CANCELED,result);}
    }
}
