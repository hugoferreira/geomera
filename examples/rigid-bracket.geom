sketch rigid_bracket
    units mm
    point A, B, C, D
    line AB = A -- B
    line BC = B -- C
    line CD = C -- D
    line DA = D -- A
    circle H
    constrain
        rigid
            A = (0, 0)
            B = (20, 0)
            C = (20, 10)
            D = (0, 10)
            H.center = (10, 5)
            H.radius = 2
        A = origin
        angle(X, AB) = -30
    render
        dimensions on
