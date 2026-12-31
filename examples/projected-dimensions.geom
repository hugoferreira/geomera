sketch projected_dimensions
    units mm
    point A, B, C, D, E
    line Base = A -- B
    line Right = B -- C
    line Bevel = C -- D
    line Top = D -- E
    line Left = E -- A
    constrain
        A = origin
        horizontal Base
        vertical Right
        horizontal Top
        vertical Left
        distance A B along X = 42
        distance B C along Y = 14
        distance A E along Y = 26
        distance D C along X = 12
    render
        dimension distance A B along X below
        dimension distance A E along Y left
        dimension distance B C along Y right
        dimension length Bevel above
