sketch first_bracket
    units mm
    param width = 60 mm
    param depth = width/2
    param bore = width/6
    point A, B, C, D
    line AB = A -- B
    line BC = B -- C
    line CD = C -- D
    line DA = D -- A
    circle Hole
    constrain
        A = origin
        angle AB = 0
        length AB = width
        angle AB BC = -90
        length BC = depth
        parallel AB CD
        parallel BC DA
        Hole.center = midpoint(A, C)
        Hole.diameter = bore
    render
        dimension length AB below
        dimension length BC right
        dimension Hole.diameter
