sketch bounded_line
    point A, B, P
    line Rail = A -- B
    constrain
        Rail = (0, 0) -- (25, 0)
        on P Rail
        P.x = 18
