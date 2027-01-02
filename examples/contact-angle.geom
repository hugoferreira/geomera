sketch contact_angle
    units mm
    point A, B, O, L, R, P
    arc Cap = A -- B around O
    line Edge = L -- R
    constrain
        Cap = (16, 0) -- (0, 16) around (0, 0)
        Cap.sweep = 270
        Edge = (-24, 0) -- (-7, 0)
        P = (-16, 0)
        angle(Edge, Cap, P) >= -100
        angle(Edge, Cap, P) <= -80
    render
        dimension angle(Edge, Cap, P)
