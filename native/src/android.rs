use crate::youtube::{Video, parse_api};
use jni::{Env, JavaVM, JValue, jni_sig, jni_str, objects::{JObject, JString}};
use winit::platform::android::activity::AndroidApp;

#[derive(Clone)]
pub struct Android(pub AndroidApp);

impl Android {
    fn call<T>(&self, invoke: impl for<'local> FnOnce(&mut Env<'local>, JObject<'local>) -> jni::errors::Result<T>) -> Result<T, String> {
        // AndroidApp mantiene la referencia global a la actividad.
        let vm = unsafe { JavaVM::from_raw(self.0.vm_as_ptr().cast()) };
        vm.attach_current_thread(|env| {
            let activity = unsafe { JObject::from_raw(env, self.0.activity_as_ptr().cast()) };
            invoke(env, activity)
        }).map_err(|_| "No se pudo completar la solicitud en Android.".into())
    }

    pub fn pick(&self, multiple: bool) -> Result<(), String> {
        self.call(|env, activity| {
            env.call_method(&activity, jni_str!("pickAudio"), jni_sig!((multiple: boolean) -> void), &[JValue::Bool(multiple)])?;
            Ok(())
        })
    }

    pub fn open_desktop_remote(&self) -> Result<(), String> {
        self.call(|env, activity| {
            env.call_method(&activity, jni_str!("openDesktopRemote"), jni_sig!(() -> void), &[])?;
            Ok(())
        })
    }

    pub fn browse(&self, url: &str) -> Result<(), String> {
        self.call(|env, activity| {
            let url = env.new_string(url)?;
            env.call_method(&activity, jni_str!("openYoutube"), jni_sig!((url: java.lang.String) -> void), &[JValue::Object(url.as_ref())])?;
            Ok(())
        })
    }

    pub fn search(&self, query: &str, key: &str) -> Result<Vec<Video>, String> {
        let body = self.call(|env, activity| {
            let query = env.new_string(query)?;
            let key = env.new_string(key)?;
            let value = env.call_method(&activity, jni_str!("youtubeMetadata"),
                jni_sig!((query: java.lang.String, key: java.lang.String) -> java.lang.String),
                &[JValue::Object(query.as_ref()), JValue::Object(key.as_ref())])?.l()?;
            if value.is_null() {
                return Ok(None);
            }
            let string = env.cast_local::<JString>(value)?;
            Ok(Some(string.try_to_string(env)?))
        })?;
        parse_api(body.ok_or("Revisa la clave de YouTube y su cuota.")?.as_bytes())
    }
}
