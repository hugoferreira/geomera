sketch bracket
    units mm
    point A, B, C, D
    line AB = A -- B
    line BC = B -- C
    line CD = C -- D
    line DA = D -- A
    circle H
    constrain
        A = origin
        horizontal AB
        vertical BC
        parallel AB CD
        parallel BC DA
        AB.length = 80
        BC.length = 40
        H.center = midpoint(A, C)
        H.diameter = 10
    render
        dimensions on
        construction off
