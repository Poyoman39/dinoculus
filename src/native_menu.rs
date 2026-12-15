use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSEvent, NSImage, NSMenu, NSMenuItem};
use objc2_foundation::NSString;

const IMAGE_VISIBILITY_VISIBLE: isize = 1;

const STATE_ON: isize = 1;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<Option<isize>>]
    struct MenuTarget;

    impl MenuTarget {
        #[unsafe(method(pick:))]
        fn pick(&self, sender: &NSMenuItem) {
            self.ivars().set(Some(sender.tag()));
        }
    }
);

pub fn show_context_menu<'a>(items: impl IntoIterator<Item = (String, &'a str)>) -> Option<usize> {
    let mtm = MainThreadMarker::new()?;
    let target = MenuTarget::alloc(mtm).set_ivars(Cell::new(None));
    let target: Retained<MenuTarget> = unsafe { msg_send![super(target), init] };
    let menu = NSMenu::new(mtm);
    items
        .into_iter()
        .zip(0..)
        .for_each(|((label, symbol), tag)| {
            let item = NSMenuItem::new(mtm);
            item.setTitle(&NSString::from_str(&label));
            item.setTag(tag);
            item.setImage(
                NSImage::imageWithSystemSymbolName_accessibilityDescription(
                    &NSString::from_str(symbol),
                    None,
                )
                .as_deref(),
            );
            if item.respondsToSelector(sel!(setPreferredImageVisibility:)) {
                unsafe {
                    let _: () =
                        msg_send![&item, setPreferredImageVisibility: IMAGE_VISIBILITY_VISIBLE];
                }
            }
            unsafe {
                item.setTarget(Some(&target));
                item.setAction(Some(sel!(pick:)));
            }
            menu.addItem(&item);
        });
    pop_up_menu(&menu, &target)
}

pub fn show_choice_menu(items: impl IntoIterator<Item = (String, bool, bool)>) -> Option<usize> {
    let mtm = MainThreadMarker::new()?;
    let target = MenuTarget::alloc(mtm).set_ivars(Cell::new(None));
    let target: Retained<MenuTarget> = unsafe { msg_send![super(target), init] };
    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    items
        .into_iter()
        .zip(0..)
        .for_each(|((label, checked, enabled), tag)| {
            let item = NSMenuItem::new(mtm);
            item.setTitle(&NSString::from_str(&label));
            item.setTag(tag);
            item.setEnabled(enabled);
            unsafe {
                let _: () = msg_send![&item, setState: if checked { STATE_ON } else { 0 }];
                item.setTarget(Some(&target));
                item.setAction(Some(sel!(pick:)));
            }
            menu.addItem(&item);
        });
    pop_up_menu(&menu, &target)
}

fn pop_up_menu(menu: &NSMenu, target: &MenuTarget) -> Option<usize> {
    menu.popUpMenuPositioningItem_atLocation_inView(None, NSEvent::mouseLocation(), None);
    target
        .ivars()
        .get()
        .and_then(|tag| usize::try_from(tag).ok())
}
