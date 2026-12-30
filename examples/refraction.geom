sketch refraction
    param index_ratio = 1.5
    point A, Hit, B, U, V
    line Incoming = A -- Hit
    line Outgoing = Hit -- B
    line Surface = U -- V
    constrain
        A = (-3, -4)
        Hit = origin
        Surface = (-8, 0) -- (8, 0)
        length Outgoing = 5
        refract Incoming Outgoing at Hit across Surface ratio index_ratio
