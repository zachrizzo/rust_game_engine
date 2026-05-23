// First-person starter script.
// Attached to a player entity via the editor or scene file.

print("game started — first person template");

fn on_update(entity_id, dt) {
    // Example: log position every ~1 second.
    let pos = get_translation(entity_id);
    log("player pos: " + pos.x + ", " + pos.y + ", " + pos.z);
}
