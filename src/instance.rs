//! The running browser of a profile: later launches reach it here. Unlike
//! `enzui_widgets::single_instance`, a launch is seen before a window is
//! raised for it, because a web app raises its own window.
use enzui_core::activation::dbus::{
    ApplicationService, ApplicationServiceError as Error, ApplicationStart,
};
use enzui_core::activation::{
    ActivationBroker, ActivationContext, ApplicationIntent, InboundActivationToken,
};
use iced::{Subscription, Task, window};
use std::time::Instant;

const DRAIN_LIMIT: usize = 16;

pub(crate) struct Instance {
    service: Option<ApplicationService>,
    broker: ActivationBroker,
}

/// A launch another process handed over, with what lets a window come forward.
pub(crate) struct Launch {
    pub(crate) intent: ApplicationIntent,
    pub(crate) context: Option<ActivationContext>,
}

impl Instance {
    /// Claims `identity`, or hands `intent` to the browser that holds it and
    /// returns `None`.
    pub(crate) fn start(identity: &str, intent: &ApplicationIntent) -> Option<Self> {
        let mut token = InboundActivationToken::from_env().ok().flatten();
        let service = match ApplicationService::connect_or_forward_with_token(
            identity,
            Some(intent),
            &mut token,
        ) {
            Ok(ApplicationStart::Reused) => return None,
            Ok(ApplicationStart::Owner(service)) => Some(service),
            // A refused launch must never start a second owner of the profile.
            Err(error @ (Error::Forward(_) | Error::NameNotAcquired(_))) => {
                eprintln!("The running browser did not take this launch: {error}");
                return None;
            }
            Err(error) => {
                eprintln!("Later launches cannot reach this browser: {error}");
                None
            }
        };
        Some(Self {
            service,
            broker: ActivationBroker::default(),
        })
    }

    pub(crate) fn subscription<Message: Send + 'static>(
        &self,
        on_launch: fn() -> Message,
    ) -> Subscription<Message> {
        self.service
            .as_ref()
            .map_or_else(Subscription::none, |service| {
                service
                    .wake_subscription(1)
                    .with(on_launch)
                    .map(|(on_launch, _)| on_launch())
            })
    }

    pub(crate) fn drain(&mut self) -> Vec<Launch> {
        let Some(service) = self.service.as_mut() else {
            return Vec::new();
        };
        service
            .drain(&mut self.broker, Instant::now(), DRAIN_LIMIT)
            .into_iter()
            .map(|call| Launch {
                intent: call.intent,
                context: call.context,
            })
            .collect()
    }
}

pub(crate) fn raise<Message: Send + 'static>(
    window: window::Id,
    context: Option<ActivationContext>,
) -> Task<Message> {
    match context {
        Some(context) => context.activate(window, Instant::now()).discard(),
        None => window::gain_focus(window),
    }
}
