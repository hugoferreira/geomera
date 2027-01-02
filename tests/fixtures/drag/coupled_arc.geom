sketch drag_arc_center
    point L, R, B, C, W
    arc Cap = L -- R around B
    line Right = R -- C
    line Left = C -- L
    reference material = area(Cap)
    constrain
        L = (-2, 0)
        R = (2, 0)
        B.x = 0
        B.y = -2
        C = (0, -3)
        Cap.sweep >= 5
        W.x = 0
        on W Cap
    render
        hatch Cap angle 0 spacing 0.2
