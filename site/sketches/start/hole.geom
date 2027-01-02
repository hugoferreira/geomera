sketch first_bracket
    units mm
    point A, B, C, D
    line AB = A -- B
    line BC = B -- C
    line CD = C -- D
    line DA = D -- A
    circle Hole
    constrain
        A = origin
        angle(X, AB) = 0
        AB.length = 60
        angle(AB, BC) = -90
        BC.length = 30
        parallel AB CD
        parallel BC DA
        Hole.center = midpoint(A, C)
        Hole.diameter = 10
