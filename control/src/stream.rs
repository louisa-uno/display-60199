use std::{pin::Pin, task::Poll};

use bluer::DeviceEvent;
use dioxus::hooks::UnboundedReceiver;
use futures_util::{future::Either, stream::FusedStream, Stream, StreamExt};
use pin_project::pin_project;

use crate::BluetoothServiceSignal;

#[pin_project]
pub(crate) struct StreamCombinator {
    #[pin]
    left: UnboundedReceiver<BluetoothServiceSignal>,
    right: Option<Pin<Box<dyn FusedStream<Item = DeviceEvent>>>>,
}

impl StreamCombinator {
    pub fn new(rx: UnboundedReceiver<BluetoothServiceSignal>) -> Self {
        Self {
            left: rx,
            right: None,
        }
    }

    pub fn set_events<E: Stream<Item = DeviceEvent> + 'static>(&mut self, events: E) {
        self.right.replace(Box::pin(events.fuse()));
    }

    pub fn clear_events_stream(&mut self) {
        self.right = None;
    }
}

impl Stream for StreamCombinator {
    type Item = Either<BluetoothServiceSignal, DeviceEvent>;

    fn poll_next(
        self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        let this = self.project();
        match this.left.poll_next(cx) {
            Poll::Ready(r) => return Poll::Ready(r.map(Either::Left)),
            Poll::Pending => (),
        }
        if let Some(ref mut r) = this.right {
            match r.as_mut().poll_next(cx) {
                Poll::Pending => Poll::Pending,
                Poll::Ready(Some(ev)) => Poll::Ready(Some(Either::Right(ev))),
                Poll::Ready(None) => {
                    *this.right = None;
                    Poll::Pending
                }
            }
        } else {
            Poll::Pending
        }
    }
}
