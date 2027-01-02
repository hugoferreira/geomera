sketch fixed_dimensions
    units mm
    point A, B, C, D, E
    line First = A -- B
    line Second = B -- C
    line Right = C -- D
    line Top = D -- E
    line Left = E -- A
    constrain
        A = origin
        B = (24, 0)
        C = (60, 0)
        D = (60, 22)
        E = (0, 22)
    render
        dimension First.length below 6
        dimension Second.length below 6
        dimension projection(A, C, X) below 14
        dimension Right.length right 8
