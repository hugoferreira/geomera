sketch triangular_grid
    units mm
    grid 0.8 cm triangular
    point A, B, C
    line Base = A -- B
    line Right = B -- C
    line Left = C -- A
    constrain
        A = origin
        angle(X, Base) = 0
        Base.length = 32
        angle(X, Right) = -120
        Right.length = Base.length
        snap A, B, C
    render
        dimension Base.length below
