sketch extend_arc_to_path
    point A, B, U, V
    construction point O
    construction arc Guide = A -- B around O
    point Hit = extended(Guide, Boundary)
    arc Tail = B -- Hit
    line Boundary = U -- V

    constrain
        O = origin
        A = (10, 0)
        Guide.sweep = -90
        Boundary = (-6, -10) -- (-6, 10)
        continue Tail Guide

    render
        construction on
        dimension Tail.sweep
