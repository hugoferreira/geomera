sketch drag_mixed
    units mm
    point L, R, O, T, A, B, J, C, D, P, Q, W, E, F, N, M
    line Base = L -- R
    arc Cap = R -- T around O
    spline First = controls T, A, B, J
    spline Next = controls J, C, D, L
    construction line Marker = Q -- M
    reference material = area(Base)
    reference outline = perimeter(Base)
    constrain
        L = (-4, 0)
        R = (4, 0)
        T = (4, 4)
        O = (4, 2)
        Cap.sweep = -180
        A = (3, 4)
        B = (1, 4.3)
        J = (0, 4)
        D = (-4, 2)
        smooth First Next derivative
        on P First at 0.4
        on Q Next at 0.6
        W = midpoint(Cap)
        E = midpoint(P, Q)
        F = midpoint(W, P)
        N = midpoint(E, F)
        M = midpoint(N, Q)
        distance(B, C) >= 0.25
    render
        hatch Base angle 25 spacing 0.25
