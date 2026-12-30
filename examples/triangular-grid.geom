sketch triangular_grid
    units mm
    grid 8 triangular
    point A, B, C
    line Base = A -- B
    line Right = B -- C
    line Left = C -- A
    constrain
        A = origin
        angle Base = 0
        length Base = 32
        angle Right = -120
        length Right = length Base
        snap A, B, C
    render
        dimension length Base below
