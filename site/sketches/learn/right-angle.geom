sketch right_angle
    point A, B, C
    line Base = A -- B
    line Rise = B -- C
    constrain
        A = origin
        angle(X, Base) = 0
        Base.length = 25
        perpendicular Base Rise
        Rise.length = 12
        left C of Base
    render
        dimension angle(Base, Rise)
