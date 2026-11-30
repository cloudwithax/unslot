use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use slot_store::{Cart, Platform};
use slot_ui::{
    board_face, cart_face, cart_interior, gb_shell_of, padded, spin_faces, CartFace, SpinFaces,
    TURN_PAD,
};

/// What the highlighted cart is drawn with off the shelf: the core picker's insides and lid, and
/// for a UMD, its face split for the spin in the slot.
pub struct BuiltFaces {
    pub platform: Platform,
    pub stem: String,
    pub interior: CartFace,
    pub board: CartFace,
    pub lid: CartFace,
    pub spin: Option<SpinFaces>,
}

pub struct FaceBuilder {
    requests: Sender<Cart>,
    built: Receiver<BuiltFaces>,
}

impl FaceBuilder {
    pub fn spawn() -> Self {
        let (requests, inbox) = mpsc::channel::<Cart>();
        let (outbox, built) = mpsc::channel();
        let spawned = thread::Builder::new()
            .name("slot-faces".into())
            .spawn(move || {
                while let Ok(mut cart) = inbox.recv() {
                    while let Ok(newer) = inbox.try_recv() {
                        cart = newer;
                    }
                    let face = cart_face(&cart);
                    let faces = BuiltFaces {
                        platform: cart.platform,
                        stem: cart.stem.clone(),
                        interior: if gb_shell_of(&cart).is_none() {
                            cart_interior(&cart)
                        } else {
                            CartFace {
                                rgba: vec![0; 4],
                                w: 1,
                                h: 1,
                            }
                        },
                        board: board_face(&cart),
                        lid: padded(&face, TURN_PAD),
                        spin: spin_faces(&cart, &face),
                    };
                    if outbox.send(faces).is_err() {
                        return;
                    }
                }
            });
        if let Err(e) = spawned {
            eprintln!("slot: faces: worker thread failed to start: {e}");
        }
        FaceBuilder { requests, built }
    }

    pub fn request(&self, cart: Cart) {
        let _ = self.requests.send(cart);
    }

    pub fn take(&self) -> Option<BuiltFaces> {
        let mut newest = None;
        while let Ok(faces) = self.built.try_recv() {
            newest = Some(faces);
        }
        newest
    }
}
