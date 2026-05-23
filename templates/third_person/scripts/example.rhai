// Third-person starter script.
// Attached to the player entity via the editor or scene file.

print("game started — third person template");

fn on_update(entity_id, dt) {
    // Example: log position each frame.
    let pos = get_translation(entity_id);
    log("player pos: " + pos.x + ", " + pos.y + ", " + pos.z);
}
