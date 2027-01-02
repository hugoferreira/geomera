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
        projection(A, B, X) = 42
        projection(B, C, Y) = 14
        projection(A, E, Y) = 26
        projection(D, C, X) = 12
    render
        dimension projection(A, B, X) below
        dimension projection(A, E, Y) left
        dimension projection(B, C, Y) right
        dimension Bevel.length above
