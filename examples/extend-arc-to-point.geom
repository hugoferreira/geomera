sketch extend_arc_to_point
    point A, B, Stop
    construction point O
    construction arc Guide = A -- B around O
    point Hit = extended(Guide, Stop)
    arc Tail = B -- Hit

    constrain
        O = origin
        A = (10, 0)
        Guide.sweep = -90
        Stop = (-10, 0)
        continue Tail Guide

    render
        construction on
        dimension Tail.sweep
