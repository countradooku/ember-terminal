//! Follow the light or dark appearance chosen in System Settings.
use block2::RcBlock;
use objc2::{
    rc::Retained,
    runtime::{NSObjectProtocol, ProtocolObject},
};
use objc2_foundation::{
    NSDistributedNotificationCenter, NSNotification, NSOperationQueue, NSUserDefaults, ns_string,
};
use std::ptr::NonNull;

pub fn dark() -> bool {
    NSUserDefaults::standardUserDefaults()
        .stringForKey(ns_string!("AppleInterfaceStyle"))
        .is_some_and(|s| s.to_string().eq_ignore_ascii_case("dark"))
}

pub struct Observer(Retained<ProtocolObject<dyn NSObjectProtocol>>);
impl Observer {
    /// `changed` runs on the AppKit thread.
    pub fn new(changed: impl Fn(bool) + 'static) -> Self {
        let block = RcBlock::new(move |_: NonNull<NSNotification>| changed(dark()));
        // SAFETY: the block takes the documented argument, and the main queue
        // runs it on the thread that created it.
        Self(unsafe {
            NSDistributedNotificationCenter::defaultCenter()
                .addObserverForName_object_queue_usingBlock(
                    Some(ns_string!("AppleInterfaceThemeChangedNotification")),
                    None,
                    Some(&NSOperationQueue::mainQueue()),
                    &block,
                )
        })
    }
}
impl Drop for Observer {
    fn drop(&mut self) {
        // SAFETY: this is the token returned on registration.
        unsafe { NSDistributedNotificationCenter::defaultCenter().removeObserver(self.0.as_ref()) }
    }
}
