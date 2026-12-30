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
        distance A B along x_axis = 42
        distance B C along y_axis = 14
        distance A E along y_axis = 26
        distance D C along x_axis = 12
    render
        dimension distance A B along x_axis below
        dimension distance A E along y_axis left
        dimension distance B C along y_axis right
        dimension length Bevel above
