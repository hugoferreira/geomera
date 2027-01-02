sketch supporting_line
    point A, B, P
    line Rail = A -- B
    construction line Guide = A --- P
    constrain
        Rail = (0, 0) -- (25, 0)
        on P Rail.support
        P.x = 35
    render
        construction on
