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
        angle AB = 0
        length AB = 60
        angle AB BC = -90
        length BC = 30
        parallel AB CD
        parallel BC DA
        Hole.center = midpoint(A, C)
        Hole.diameter = 10
