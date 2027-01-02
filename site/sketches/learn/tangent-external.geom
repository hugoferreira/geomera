sketch external_contact
    circle Outer, Small
    constrain
        Outer.center = origin
        Outer.radius = 18
        Small.radius = 7
        on Small.center X
        right Small.center of Y
        tangent Outer Small external
    render
        dimensions on
