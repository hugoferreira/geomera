sketch extend_to_path
    point A, B
    construction line Guide = A -- B
    point Hit = extended(Guide, Boundary)
    line Tail = B -- Hit
    circle Boundary

    constrain
        Guide = (0, 7) -- (28, 7)
        Boundary = (44, 7) radius 5

    render
        construction on
        dimension Tail.length below
