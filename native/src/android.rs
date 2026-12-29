use crate::youtube::{Fetched, Video, parse_fetched, parse_rows};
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

    fn ask(&self, fetch: bool, text: &str, limit: usize) -> Result<String, String> {
        let answer = self.call(|env, activity| {
            let text = env.new_string(text)?;
            let value = if fetch {
                env.call_method(&activity, jni_str!("youtubeFetch"), jni_sig!((id: java.lang.String) -> java.lang.String), &[JValue::Object(text.as_ref())])
            } else {
                env.call_method(&activity, jni_str!("youtubeSearch"), jni_sig!((query: java.lang.String, limit: int) -> java.lang.String), &[JValue::Object(text.as_ref()), JValue::Int(limit as i32)])
            }?.l()?;
            let string = env.cast_local::<JString>(value)?;
            string.try_to_string(env)
        })?;
        match answer.strip_prefix('!') {
            Some(reason) => Err(reason.into()),
            None => Ok(answer),
        }
    }

    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<Video>, String> { parse_rows(&self.ask(false, query, limit)?) }

    pub fn fetch(&self, id: &str) -> Result<Fetched, String> { parse_fetched(&self.ask(true, id, 0)?) }

    pub fn percent(&self) -> i32 {
        self.call(|env, activity| env.call_method(&activity, jni_str!("youtubePercent"), jni_sig!(() -> int), &[])?.i()).unwrap_or(0)
    }
}
