use std::{sync::Arc, thread, time::Duration};

use gpui::{
    PlatformDispatcher, Priority, PriorityQueueReceiver, PriorityQueueSender, RunnableVariant,
};
use sdl2::event::{Event, EventSender};

pub(crate) struct Dispatcher {
    main_thread: thread::ThreadId,
    foreground: PriorityQueueSender<RunnableVariant>,
    background: PriorityQueueSender<RunnableVariant>,
    events: EventSender,
    wake_event: u32,
}

impl Dispatcher {
    pub(crate) fn new(
        events: &sdl2::EventSubsystem,
    ) -> anyhow::Result<(Arc<Self>, PriorityQueueReceiver<RunnableVariant>)> {
        // The event carries no pointers. Runnable ownership stays in GPUI's queue.
        let wake_event = unsafe { events.register_event() }.map_err(anyhow::Error::msg)?;
        let (foreground, receiver) = PriorityQueueReceiver::new();
        let (background, background_receiver) = PriorityQueueReceiver::<RunnableVariant>::new();
        let workers = thread::available_parallelism().map_or(2, |count| count.get().clamp(2, 4));
        for index in 0..workers {
            let work = background_receiver.clone();
            thread::Builder::new()
                .name(format!("gpui-webos-worker-{index}"))
                .spawn(move || {
                    for runnable in work.iter() {
                        runnable.run();
                    }
                })?;
        }
        let dispatcher = Arc::new(Self {
            main_thread: thread::current().id(),
            foreground,
            background,
            events: events.event_sender(),
            wake_event,
        });
        Ok((dispatcher, receiver))
    }

    pub(crate) fn wake(&self) {
        let _ = self.events.push_event(Event::User {
            timestamp: 0,
            window_id: 0,
            type_: self.wake_event,
            code: 0,
            data1: std::ptr::null_mut(),
            data2: std::ptr::null_mut(),
        });
    }
}

impl PlatformDispatcher for Dispatcher {
    fn is_main_thread(&self) -> bool {
        thread::current().id() == self.main_thread
    }

    fn dispatch(&self, runnable: RunnableVariant, priority: Priority) {
        let _ = self.background.send(priority, runnable);
    }

    fn dispatch_on_main_thread(&self, runnable: RunnableVariant, priority: Priority) {
        match self.foreground.send(priority, runnable) {
            Ok(()) => self.wake(),
            Err(runnable) if !self.is_main_thread() => {
                // A foreground runnable can contain a !Send future. When the loop
                // is shut down it cannot safely be dropped by a producer thread.
                std::mem::forget(runnable);
            }
            Err(_) => {}
        }
    }

    fn dispatch_after(&self, duration: Duration, runnable: RunnableVariant) {
        smol::spawn(async move {
            smol::Timer::after(duration).await;
            runnable.run();
        })
        .detach();
    }

    fn spawn_realtime(&self, f: Box<dyn FnOnce() + Send>) {
        thread::spawn(f);
    }
}
