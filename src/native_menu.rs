use std::cell::{Cell, OnceCell};

use cpui::Waker;
use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSMenuItem};
use objc2_foundation::NSString;

const SETTINGS_ITEM_INDEX: isize = 2;

struct SettingsRequest {
    waker: Waker,
    pending: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = SettingsRequest]
    struct SettingsTarget;

    impl SettingsTarget {
        #[unsafe(method(openSettings:))]
        fn open_settings(&self, _sender: &NSMenuItem) {
            self.ivars().pending.set(true);
            self.ivars().waker.wake();
        }
    }
);

thread_local! {
    static SETTINGS_TARGET: OnceCell<Option<Retained<SettingsTarget>>> = const { OnceCell::new() };
}

pub fn take_settings_request(waker: impl FnOnce() -> Waker) -> bool {
    SETTINGS_TARGET.with(|target| {
        target
            .get_or_init(|| add_settings_item(waker()))
            .as_ref()
            .is_some_and(|target| target.ivars().pending.replace(false))
    })
}

fn add_settings_item(waker: Waker) -> Option<Retained<SettingsTarget>> {
    let mtm = MainThreadMarker::new()?;
    let app_menu = NSApplication::sharedApplication(mtm)
        .mainMenu()?
        .itemAtIndex(0)?
        .submenu()?;
    let target = SettingsTarget::alloc(mtm).set_ivars(SettingsRequest {
        waker,
        pending: Cell::new(false),
    });
    let target: Retained<SettingsTarget> = unsafe { msg_send![super(target), init] };
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Settings…"),
            Some(sel!(openSettings:)),
            &NSString::from_str(","),
        )
    };
    unsafe { item.setTarget(Some(&target)) };
    app_menu.insertItem_atIndex(&NSMenuItem::separatorItem(mtm), SETTINGS_ITEM_INDEX);
    app_menu.insertItem_atIndex(&item, SETTINGS_ITEM_INDEX);
    Some(target)
}
