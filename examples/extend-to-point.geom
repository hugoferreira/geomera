sketch extend_to_point
    point A, B, Stop
    construction line Guide = A -- B
    point Hit = extended(Guide, Stop)
    line Tail = B -- Hit

    constrain
        Guide = (0, 7) -- (28, 7)
        Stop = (43, 7)

    render
        construction on
        dimension Tail.length below
