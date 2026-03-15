// Player controller script.
//
// Attached to an entity with a Transform component.
// Moves the entity forward each frame based on input.

let speed = 5.0;
let dt = delta_time();

let pos = get_translation(entity);

// Simple forward movement (placeholder — replace with input handling).
let new_z = pos.z - speed * dt;
set_translation(entity, pos.x, pos.y, new_z);
