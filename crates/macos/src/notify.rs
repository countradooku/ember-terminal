//! Notification Center. It accepts alerts only from an app bundle, so a bare
//! executable reports `Unavailable` and the caller picks another route.
use block2::{Block, RcBlock};
use objc2::{
    DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_foundation::{MainThreadMarker, NSBundle, NSError};
use objc2_user_notifications::*;
use std::cell::RefCell;

type Click = Box<dyn Fn(String)>;
struct State {
    click: Click,
}
define_class!(
    // SAFETY: NSObject has no subclassing requirements.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "HiokeNotificationDelegate"]
    #[ivars = State]
    struct Delegate;
    unsafe impl NSObjectProtocol for Delegate {}
    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        // Show alerts for background tabs while another Hioke window is active.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn present(
            &self,
            _: &UNUserNotificationCenter,
            _: &UNNotification,
            done: &Block<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            done.call((
                UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::List,
            ))
        }
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn respond(
            &self,
            _: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            done: &Block<dyn Fn()>,
        ) {
            // SAFETY: a constant exported by the framework.
            let opened = unsafe { UNNotificationDefaultActionIdentifier };
            if *response.actionIdentifier() == *opened {
                let id = response.notification().request().identifier().to_string();
                (self.ivars().click)(id)
            }
            done.call(())
        }
    }
);
thread_local! {
    // The center keeps only a weak reference to its delegate.
    static DELEGATE: RefCell<Option<Retained<Delegate>>> = const { RefCell::new(None) };
}

pub fn available() -> bool {
    NSBundle::mainBundle().bundleIdentifier().is_some()
}
/// Receive the identifier of each alert the user clicks. Must be installed
/// before the app finishes launching to catch a click that started it.
pub fn on_click(click: impl Fn(String) + 'static) {
    let Some(mtm) = MainThreadMarker::new().filter(|_| available()) else {
        return;
    };
    let this = Delegate::alloc(mtm).set_ivars(State {
        click: Box::new(click),
    });
    // SAFETY: NSObject's plain initializer.
    let delegate: Retained<Delegate> = unsafe { msg_send![super(this), init] };
    UNUserNotificationCenter::currentNotificationCenter()
        .setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    DELEGATE.with(|d| *d.borrow_mut() = Some(delegate));
}

fn message(error: *mut NSError) -> Option<String> {
    // SAFETY: the framework passes null or an error valid for this call.
    unsafe { error.as_ref() }.map(|e| e.localizedDescription().to_string())
}
/// Ask for permission the first time, then deliver. `failed` gets the reason
/// an alert could not be shown and may run on any thread.
pub fn send(id: &str, title: &str, body: &str, failed: impl Fn(String) + Send + Sync + 'static) {
    let failed = std::sync::Arc::new(failed);
    let (id, title, body) = (id.to_owned(), title.to_owned(), body.to_owned());
    let granted = RcBlock::new(move |granted: Bool, error: *mut NSError| {
        if !granted.as_bool() {
            failed(message(error).unwrap_or_else(|| "not allowed in System Settings".into()));
            return;
        }
        let content = UNMutableNotificationContent::new();
        content.setTitle(&crate::string(&title));
        content.setBody(&crate::string(&body));
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
            &crate::string(&id),
            &content,
            None,
        );
        let failed = failed.clone();
        let done = RcBlock::new(move |error: *mut NSError| {
            if let Some(e) = message(error) {
                failed(e)
            }
        });
        UNUserNotificationCenter::currentNotificationCenter()
            .addNotificationRequest_withCompletionHandler(&request, Some(&done));
    });
    UNUserNotificationCenter::currentNotificationCenter()
        .requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert, &granted);
}
