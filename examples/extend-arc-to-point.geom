sketch extend_arc_to_point
    point A, B, Stop
    construction point O
    construction arc Guide = A -- B around O
    arc Extended = Guide from A to Stop

    constrain
        O = origin
        A = (10, 0)
        B = (0, 10)
        Stop = (-10, 0)

    render
        construction on
        dimension Extended.sweep
