sketch trim_with_guides
    # Straight trim: use the crossing as the kept segment's endpoint.
    point LineStart, Low, High
    construction point LineEnd
    construction line LineGuide = LineStart -- LineEnd
    line LineCutter = Low -- High
    point LineCut = intersection(LineGuide, LineCutter)
    line KeptLine = LineStart -- LineCut

    # Arc trim: the guide supplies the kept arc's center and direction.
    point ArcStart, Bottom, Top
    construction point ArcEnd, Center
    construction arc ArcGuide = ArcStart -- ArcEnd around Center
    line ArcCutter = Bottom -- Top
    point ArcCut = intersection(ArcGuide, ArcCutter)
    arc KeptArc = ArcStart -- ArcCut

    constrain
        LineGuide = (0, 7) -- (28, 7)
        LineCutter = (16, -5) -- (16, 19)
        along KeptLine LineGuide

        ArcStart = (72, 0)
        Center = (56, 0)
        ArcGuide.sweep = -180
        ArcCutter = (48, -21) -- (48, 21)
        along KeptArc ArcGuide

    render
        construction off
