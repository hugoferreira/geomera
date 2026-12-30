sketch ordered_arc
    point O, A, P, Q, B
    arc Cap = A -- B around O
    constrain
        O = origin
        A = (12, 0)
        P = (0, 12)
        Q = (-12, 0)
        B = (0, -12)
        Cap.sweep >= -300
        Cap.sweep <= -240
        before P Q on Cap
    render
        dimension Cap.sweep
