//! Sparkle's standard updater, reading `SUFeedURL` and `SUPublicEDKey` from the bundle's Info.plist.
//!
//! Scheduled update alerts use Sparkle's gentle reminders: Sparkle shows its alert itself only
//! when it can take focus, such as right after launch, and otherwise hands the version to
//! `pending_version`, which the title bar shows until the user looks at the update.
#![allow(unsafe_code)]

use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::{Allocated, Retained},
    runtime::{AnyClass, AnyObject, NSObject},
};
use objc2_foundation::{NSBundle, NSString, ns_string};
use rune::Waker;
use std::cell::{Cell, RefCell};

struct Ivars {
    pending: RefCell<Option<String>>,
    changed: Cell<bool>,
    wake: Waker,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and Reminders does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    struct Reminders;

    // SAFETY: the signatures match SPUStandardUserDriverDelegate in Sparkle 2.11.0.
    impl Reminders {
        #[unsafe(method(supportsGentleScheduledUpdateReminders))]
        fn supports_gentle_reminders(&self) -> bool {
            true
        }

        #[unsafe(method(standardUserDriverShouldHandleShowingScheduledUpdate:andInImmediateFocus:))]
        fn should_handle_scheduled_update(&self, _update: &AnyObject, immediate_focus: bool) -> bool {
            immediate_focus
        }

        #[unsafe(method(standardUserDriverWillHandleShowingUpdate:forUpdate:state:))]
        fn will_handle_showing_update(&self, handled: bool, update: &AnyObject, _state: &AnyObject) {
            if !handled {
                // SAFETY: SUAppcastItem.displayVersionString is a nonnull NSString.
                let version: Retained<NSString> = unsafe { msg_send![update, displayVersionString] };
                self.set_pending(Some(version.to_string()));
            }
        }

        #[unsafe(method(standardUserDriverDidReceiveUserAttentionForUpdate:))]
        fn did_receive_attention(&self, _update: &AnyObject) {
            self.set_pending(None);
        }

        #[unsafe(method(standardUserDriverWillFinishUpdateSession))]
        fn will_finish_session(&self) {
            self.set_pending(None);
        }
    }
);

impl Reminders {
    fn set_pending(&self, version: Option<String>) {
        let ivars = self.ivars();
        *ivars.pending.borrow_mut() = version;
        ivars.changed.set(true);
        (ivars.wake)();
    }
}

pub struct Updater {
    controller: Retained<AnyObject>,
    reminders: Retained<Reminders>,
}

impl Updater {
    /// Whether this process runs from a bundle that names an update feed. `cargo run` does not,
    /// and Sparkle would only report that it cannot start there.
    pub fn configured() -> bool {
        NSBundle::mainBundle()
            .objectForInfoDictionaryKey(ns_string!("SUFeedURL"))
            .is_some()
    }

    pub fn start(wake: Waker) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        if !Self::configured() {
            return None;
        }
        let reminders = Reminders::alloc(mtm).set_ivars(Ivars {
            pending: RefCell::new(None),
            changed: Cell::new(false),
            wake,
        });
        // SAFETY: NSObject's init on a freshly allocated subclass.
        let reminders: Retained<Reminders> = unsafe { msg_send![super(reminders), init] };
        let class = AnyClass::get(c"SPUStandardUpdaterController")?;
        // SAFETY: -initWithStartingUpdater:updaterDelegate:userDriverDelegate: on the main thread.
        // The user driver holds its delegate weakly, so `reminders` lives in the Updater.
        let controller: Retained<AnyObject> = unsafe {
            let controller: Allocated<AnyObject> = msg_send![class, alloc];
            msg_send![
                controller,
                initWithStartingUpdater: true,
                updaterDelegate: None::<&AnyObject>,
                userDriverDelegate: &*reminders
            ]
        };
        Some(Self {
            controller,
            reminders,
        })
    }

    fn updater(&self) -> Retained<AnyObject> {
        // SAFETY: SPUStandardUpdaterController.updater is a nonnull SPUUpdater.
        unsafe { msg_send![&*self.controller, updater] }
    }

    pub fn check(&self) {
        // SAFETY: -checkForUpdates: accepts a nil sender.
        unsafe { msg_send![&*self.controller, checkForUpdates: None::<&AnyObject>] }
    }

    pub fn can_check(&self) -> bool {
        // SAFETY: SPUUpdater.canCheckForUpdates is a BOOL property.
        unsafe { msg_send![&*self.updater(), canCheckForUpdates] }
    }

    pub fn checks_automatically(&self) -> bool {
        // SAFETY: SPUUpdater.automaticallyChecksForUpdates is a BOOL property.
        unsafe { msg_send![&*self.updater(), automaticallyChecksForUpdates] }
    }

    pub fn set_checks_automatically(&self, on: bool) {
        // SAFETY: as above.
        unsafe { msg_send![&*self.updater(), setAutomaticallyChecksForUpdates: on] }
    }

    /// Sparkle downloads updates in the background and installs them when the app quits.
    pub fn installs_automatically(&self) -> bool {
        // SAFETY: SPUUpdater.automaticallyDownloadsUpdates is a BOOL property.
        unsafe { msg_send![&*self.updater(), automaticallyDownloadsUpdates] }
    }

    pub fn set_installs_automatically(&self, on: bool) {
        // SAFETY: as above.
        unsafe { msg_send![&*self.updater(), setAutomaticallyDownloadsUpdates: on] }
    }

    /// The version of a scheduled update the user has not looked at yet.
    pub fn pending_version(&self) -> Option<String> {
        self.reminders.ivars().pending.borrow().clone()
    }

    /// Whether Sparkle changed what the update controls show since the last call.
    pub fn take_changed(&self) -> bool {
        self.reminders.ivars().changed.replace(false)
    }

    pub fn version() -> String {
        NSBundle::mainBundle()
            .objectForInfoDictionaryKey(ns_string!("CFBundleShortVersionString"))
            .and_then(|v| v.downcast::<NSString>().ok())
            .map_or_else(|| env!("CARGO_PKG_VERSION").to_owned(), |v| v.to_string())
    }
}
