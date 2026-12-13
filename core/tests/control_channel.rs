use manifold_protocol::control::{Control, FeedInfo, encode};
use manifold_protocol::control_channel::{ControlChannel, MAX_ATTEMPTS, RESEND_AFTER_MS};

#[derive(Default)]
struct Wired {
    a: ControlChannel,
    b: ControlChannel,
    to_a: Vec<Vec<u8>>,
    to_b: Vec<Vec<u8>>,
    received: Vec<Control>,
    sent_by_b: Vec<Vec<u8>>,
    failed: bool,
}

impl Wired {
    fn send(&mut self, control: Control, now: i64) {
        let bytes = self.a.send(&control, now);
        self.to_b.push(bytes);
    }

    fn tick(&mut self, now: i64) {
        let tick = self.a.tick(now);
        self.to_b.extend(tick.resend);
        self.failed |= tick.failed;
    }

    fn deliver_to_b(&mut self, bytes: &[u8]) {
        let received = self.b.receive(bytes);
        if let Some(reply) = received.reply {
            self.sent_by_b.push(reply.clone());
            self.to_a.push(reply);
        }
        self.received.extend(received.message);
    }

    fn pump(&mut self, mut lost: impl FnMut(&[u8]) -> bool) {
        for _ in 0..10 {
            for bytes in std::mem::take(&mut self.to_b) {
                if !lost(&bytes) {
                    self.deliver_to_b(&bytes);
                }
            }
            for bytes in std::mem::take(&mut self.to_a) {
                if !lost(&bytes) {
                    let received = self.a.receive(&bytes);
                    self.to_b.extend(received.reply);
                }
            }
        }
    }
}

#[test]
fn a_message_is_delivered_once_and_acknowledged() {
    let mut wired = Wired::default();
    wired.send(Control::PairConfirm, 0);
    wired.pump(|_| false);
    wired.tick(10_000);
    wired.pump(|_| false);
    assert_eq!(wired.received, [Control::PairConfirm]);
    assert!(!wired.failed);
}

#[test]
fn a_lost_message_is_sent_again() {
    let mut wired = Wired::default();
    let mut first = true;
    wired.send(Control::Bye, 0);
    wired.pump(|_| std::mem::take(&mut first));
    assert!(wired.received.is_empty());
    wired.tick(RESEND_AFTER_MS + 1);
    wired.pump(|_| false);
    assert_eq!(wired.received, [Control::Bye]);
}

#[test]
fn a_lost_ack_does_not_deliver_the_message_twice() {
    let mut wired = Wired::default();
    let mut acks = 0;
    let mut lose_first_ack = |bytes: &[u8]| {
        let is_ack = bytes[0] == 0;
        if is_ack {
            acks += 1;
        }
        is_ack && acks == 1
    };
    wired.send(Control::PairConfirm, 0);
    wired.pump(&mut lose_first_ack);
    wired.tick(RESEND_AFTER_MS + 1);
    wired.pump(&mut lose_first_ack);
    assert_eq!(wired.received.len(), 1);
}

#[test]
fn the_sender_gives_up_when_nothing_gets_through() {
    let mut wired = Wired::default();
    wired.send(Control::PairConfirm, 0);
    let mut now = 0;
    for _ in 0..MAX_ATTEMPTS + 2 {
        now += RESEND_AFTER_MS + 1;
        wired.tick(now);
    }
    assert!(wired.failed);
}

#[test]
fn an_older_feed_list_never_replaces_a_newer_one() {
    let mut wired = Wired::default();
    let old = encode(1, &Control::FeedList(vec![FeedInfo::new("old", 1, 1, 1, false)]));
    let new = encode(2, &Control::FeedList(vec![FeedInfo::new("new", 1, 1, 1, false)]));
    wired.deliver_to_b(&new);
    wired.deliver_to_b(&old);
    assert_eq!(wired.received, [Control::FeedList(vec![FeedInfo::new("new", 1, 1, 1, false)])]);
}

#[test]
fn pings_are_not_acknowledged_or_resent() {
    let mut wired = Wired::default();
    let mut sent = 0;
    wired.send(Control::Ping, 0);
    wired.pump(|_| {
        sent += 1;
        true
    });
    wired.tick(100_000);
    wired.pump(|_| {
        sent += 1;
        true
    });
    assert_eq!(sent, 1);
    assert!(!wired.failed);
}

#[test]
fn a_message_of_an_unknown_kind_is_acknowledged_and_ignored() {
    let mut wired = Wired::default();
    let future = [40, 0, 0, 0, 5, 1, 2, 3];
    wired.deliver_to_b(&future);
    wired.deliver_to_b(&future);
    assert!(wired.received.is_empty());
    assert_eq!(wired.sent_by_b.len(), 2, "the sender is told twice, since the first ack may be lost");
    assert_eq!(wired.sent_by_b[0], [0, 0, 0, 0, 5]);
}

#[test]
fn garbage_is_ignored() {
    let mut wired = Wired::default();
    wired.deliver_to_b(&[]);
    wired.deliver_to_b(&[1, 2, 3]);
    wired.deliver_to_b(&[99; 50]);
    assert!(wired.received.is_empty());
}
