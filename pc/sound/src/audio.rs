//! Volume of each app on Windows: the same as in the mixer, never the master volume.
use crate::{process, worker::Msg};
use std::sync::mpsc::Sender;
use windows::{
    Win32::{Foundation::PROPERTYKEY, Media::Audio::*, System::Com::*},
    core::{BOOL, GUID, Interface, PCWSTR, Ref, Result, implement},
};

#[implement(IAudioSessionEvents, IAudioSessionNotification, IMMNotificationClient)]
struct Listener(Sender<Msg>);
impl Listener {
    fn tell(&self, scan: bool) -> Result<()> { let _ = self.0.send(Msg::Volume { scan }); Ok(()) }
}
impl IAudioSessionEvents_Impl for Listener_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> { Ok(()) }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> { Ok(()) }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> { self.tell(false) }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> { Ok(()) }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> { Ok(()) }
    fn OnStateChanged(&self, s: AudioSessionState) -> Result<()> { self.tell(s == AudioSessionStateExpired) }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> { self.tell(true) }
}
impl IAudioSessionNotification_Impl for Listener_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> { self.tell(true) }
}
impl IMMNotificationClient_Impl for Listener_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> { self.tell(true) }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> { self.tell(true) }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> { Ok(()) }
}

struct Session { pid: u32, control: IAudioSessionControl2, volume: ISimpleAudioVolume }
pub struct Audio { devices: IMMDeviceEnumerator, managers: Vec<IAudioSessionManager2>, sessions: Vec<Session>, listener: windows::core::ComObject<Listener> }
impl Audio {
    pub fn new(tx: Sender<Msg>) -> Result<Self> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let listener = windows::core::ComObject::new(Listener(tx));
            devices.RegisterEndpointNotificationCallback(&listener.to_interface::<IMMNotificationClient>())?;
            let mut a = Self { devices, managers: vec![], sessions: vec![], listener };
            a.scan();
            Ok(a)
        }
    }
    fn clear(&mut self) {
        unsafe {
            for s in self.sessions.drain(..) { let _ = s.control.UnregisterAudioSessionNotification(&self.listener.to_interface::<IAudioSessionEvents>()); }
            for m in self.managers.drain(..) { let _ = m.UnregisterSessionNotification(&self.listener.to_interface::<IAudioSessionNotification>()); }
        }
    }
    /// Rebuilds the list. Looks at every output: the person may have sent the music to another speaker.
    pub fn scan(&mut self) {
        self.clear();
        unsafe {
            let Ok(all) = self.devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else { return };
            for i in 0..all.GetCount().unwrap_or(0) { let _ = self.device(&all, i); }
        }
    }
    unsafe fn device(&mut self, all: &IMMDeviceCollection, i: u32) -> Result<()> {
        unsafe {
            let m: IAudioSessionManager2 = all.Item(i)?.Activate(CLSCTX_ALL, None)?;
            m.RegisterSessionNotification(&self.listener.to_interface::<IAudioSessionNotification>())?;
            self.managers.push(m.clone());
            // new session notices only start after listing
            let list = m.GetSessionEnumerator()?;
            for n in 0..list.GetCount()? {
                let control: IAudioSessionControl2 = list.GetSession(n)?.cast()?;
                let (Ok(pid), Ok(volume)) = (control.GetProcessId(), control.cast()) else { continue };
                if pid == 0 { continue; } // system sounds
                let _ = control.RegisterAudioSessionNotification(&self.listener.to_interface::<IAudioSessionEvents>());
                self.sessions.push(Session { pid, control, volume });
            }
        }
        Ok(())
    }
    fn of(&self, id: &str) -> Vec<&Session> { self.sessions.iter().filter(|s| process::belongs(id, s.pid)).collect() }
    pub fn volume(&self, id: &str) -> Option<u8> {
        unsafe {
            let all = self.of(id);
            let s = all.iter().find(|s| s.control.GetState() == Ok(AudioSessionStateActive)).or(all.first())?;
            if s.volume.GetMute().is_ok_and(|m| m.as_bool()) { return Some(0); }
            Some((s.volume.GetMasterVolume().ok()? * 100.0).round() as u8)
        }
    }
    /// False: the app has no sound output open right now.
    pub fn set(&self, id: &str, v: u8) -> bool {
        let all = self.of(id);
        unsafe {
            for s in &all {
                let _ = s.volume.SetMasterVolume(v as f32 / 100.0, std::ptr::null());
                if v > 0 && s.volume.GetMute().is_ok_and(|m| m.as_bool()) { let _ = s.volume.SetMute(false, std::ptr::null()); }
            }
        }
        !all.is_empty()
    }
}
impl Drop for Audio {
    fn drop(&mut self) {
        self.clear();
        unsafe { let _ = self.devices.UnregisterEndpointNotificationCallback(&self.listener.to_interface::<IMMNotificationClient>()); }
    }
}
