use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0,
};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, SetEvent, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
use windows::core::{Result, w};

pub enum Startup {
    Primary(SingleInstance),
    Secondary,
}

/// Keeps a second launch from creating another window and tray icon. The
/// secondary process signals this event so the primary can restore its window.
pub struct SingleInstance {
    mutex: HANDLE,
    show_event: HANDLE,
}

impl SingleInstance {
    pub fn acquire() -> Result<Startup> {
        Self::acquire_named(
            w!("Local\\hidden-screen-recorder-single-instance"),
            w!("Local\\hidden-screen-recorder-show-window"),
        )
    }

    fn acquire_named(
        mutex_name: windows::core::PCWSTR,
        event_name: windows::core::PCWSTR,
    ) -> Result<Startup> {
        let mutex = unsafe { CreateMutexW(None, true, mutex_name) }?;
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            // Grant foreground activation before signaling so the primary can
            // raise its window as soon as it wakes up.
            unsafe {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
            }
            if let Ok(show_event) = unsafe { CreateEventW(None, false, false, event_name) } {
                unsafe {
                    let _ = SetEvent(show_event);
                    let _ = CloseHandle(show_event);
                }
            }
            unsafe {
                let _ = CloseHandle(mutex);
            }
            return Ok(Startup::Secondary);
        }

        let show_event = match unsafe { CreateEventW(None, false, false, event_name) } {
            Ok(event) => event,
            Err(error) => {
                unsafe {
                    let _ = CloseHandle(mutex);
                }
                return Err(error);
            }
        };

        Ok(Startup::Primary(Self { mutex, show_event }))
    }

    pub fn show_requested(&self) -> bool {
        unsafe { WaitForSingleObject(self.show_event, 0) == WAIT_OBJECT_0 }
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.mutex);
            let _ = CloseHandle(self.show_event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secondary_instance_signals_primary_and_exits() {
        let mutex_name = w!("Local\\test-single-instance-mutex");
        let event_name = w!("Local\\test-single-instance-event");

        let primary = match SingleInstance::acquire_named(mutex_name, event_name).unwrap() {
            Startup::Primary(guard) => guard,
            Startup::Secondary => panic!("expected primary instance"),
        };

        assert!(!primary.show_requested());

        let secondary = SingleInstance::acquire_named(mutex_name, event_name).unwrap();
        assert!(matches!(secondary, Startup::Secondary));

        assert!(primary.show_requested());
        assert!(!primary.show_requested());

        drop(primary);

        let new_primary = SingleInstance::acquire_named(mutex_name, event_name).unwrap();
        assert!(matches!(new_primary, Startup::Primary(_)));
    }
}
