mod accessory_stream;
mod audio;
mod requests;
mod running;

use jni::JNIEnv;
use jni::objects::JByteArray;
use jni::objects::JClass;
use jni::objects::JString;
use jni::sys::jboolean;
use jni::sys::jbyteArray;
use jni::sys::jstring;

use crate::running::RUNNING;
use crate::running::Running;

const FAILURE_CLASS: &str = "java/lang/IllegalStateException";

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_marslinux_link_LinkCore_start<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    state_dir: JString<'local>,
    name: JString<'local>,
) {
    let started = read_string(&mut env, &state_dir)
        .and_then(|state_dir| Ok((state_dir, read_string(&mut env, &name)?)))
        .map_err(|error| error.to_string())
        .and_then(|(state_dir, name)| Running::start(state_dir.into(), name));
    if let Err(reason) = started {
        env.throw_new(FAILURE_CLASS, reason).ok();
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_marslinux_link_LinkCore_nextNotice<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jstring {
    match RUNNING.get().and_then(Running::next_notice) {
        Some(notice) => to_java(&env, &notice),
        None => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_marslinux_link_LinkCore_nextFrame<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jbyteArray {
    match RUNNING.get().and_then(Running::next_frame) {
        Some(frame) => env
            .byte_array_from_slice(&frame)
            .map_or(std::ptr::null_mut(), JByteArray::into_raw),
        None => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_marslinux_link_LinkCore_nextAudio<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jbyteArray {
    match RUNNING.get().and_then(Running::next_audio) {
        Some(record) => env
            .byte_array_from_slice(&record)
            .map_or(std::ptr::null_mut(), JByteArray::into_raw),
        None => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_marslinux_link_LinkCore_sendRecord<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    device: JString<'local>,
    record: JByteArray<'local>,
) -> jboolean {
    let sent = read_string(&mut env, &device)
        .ok()
        .zip(env.convert_byte_array(&record).ok())
        .zip(RUNNING.get())
        .is_some_and(|((device, record), running)| running.send_record(&device, record));
    jboolean::from(sent)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_marslinux_link_LinkCore_call<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    request: JString<'local>,
) -> jstring {
    let reply = match read_string(&mut env, &request) {
        Ok(request) => match RUNNING.get() {
            Some(running) => running.call(&request),
            None => requests::failure("mars-link was not started").to_string(),
        },
        Err(error) => requests::failure(&error.to_string()).to_string(),
    };
    to_java(&env, &reply)
}

fn read_string(env: &mut JNIEnv<'_>, text: &JString<'_>) -> jni::errors::Result<String> {
    Ok(env.get_string(text)?.into())
}

fn to_java(env: &JNIEnv<'_>, text: &str) -> jstring {
    env.new_string(text)
        .map_or(std::ptr::null_mut(), JString::into_raw)
}
