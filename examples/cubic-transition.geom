sketch cubic_transition
    units mm
    point A, B, C, J, E, F, G, P
    spline First = controls A, B, C, J
    spline Next = controls J, E, F, G
    constrain
        A = origin
        B = (2, 4)
        C = (4, 2)
        J = (6, 0)
        E = (8, -2)
        F = (10, -4)
        G = (12, -5)
        on P First at 0.5
        smooth First Next derivative
