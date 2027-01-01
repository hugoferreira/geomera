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
        projection A B along X = 42
        projection B C along Y = 14
        projection A E along Y = 26
        projection D C along X = 12
    render
        dimension projection A B along X below
        dimension projection A E along Y left
        dimension projection B C along Y right
        dimension length Bevel above
