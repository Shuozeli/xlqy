"""Where to click a mine, a herb or a corpse in the 800x600 view."""


def body_point(entity: dict) -> tuple[int, int]:
    """The middle of the drawn frame of ``entity``, a row of
    ``xlqy_render().entities``: clicks are judged against that frame, and a
    small herb or a flat corpse is easily missed by a fixed offset."""
    frame = entity["pick_frame"]
    middle_x = (frame["min"][0] + frame["max"][0]) / 2
    middle_y = (frame["min"][1] + frame["max"][1]) / 2
    return (
        round(400 + entity["screen_x"] + middle_x - entity["world_x"]),
        round(300 + entity["screen_y"] + middle_y - entity["world_y"]),
    )
