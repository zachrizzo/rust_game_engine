// RTS starter script.
// Can be attached to a manager entity for custom game logic.

print("game started — rts template");

fn on_update(entity_id, dt) {
    // Example: custom game logic runs here each frame.
    log("rts tick dt=" + dt);
}
