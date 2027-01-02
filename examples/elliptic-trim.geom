sketch elliptic_trim
    units mm
    point O, A, B
    construction ellipse Guide = O axes A B
    ellipse Rim = Guide from A to B
    line Base = O -- A
    line Side = B -- O
    reference material = area(Rim)
    reference turn = Rim.sweep
    constrain
        O = origin
        A = (4, 0)
        B = (0, 2)
        Rim.sweep = -90
    render
        hatch Rim spacing 0.25 angle 0
