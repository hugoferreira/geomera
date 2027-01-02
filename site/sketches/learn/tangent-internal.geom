sketch internal_contact
    circle Outer, Small
    constrain
        Outer.center = origin
        Outer.radius = 18
        Small.radius = 7
        on Small.center X
        right Small.center of Y
        tangent Outer Small internal
    render
        dimensions on
