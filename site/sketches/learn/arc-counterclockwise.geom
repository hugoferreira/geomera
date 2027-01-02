sketch counterclockwise_arc
    point A, B
    construction point O
    arc Cap = A -- B around O
    constrain
        O = origin
        A = (16, 0)
        Cap.sweep = -90
    render
        dimension Cap.sweep
        construction on
