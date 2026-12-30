sketch trim_with_guides
    # Straight trim: use the crossing as the kept segment's endpoint.
    point LineStart, LineCut, Low, High
    construction point LineEnd
    construction line LineGuide = LineStart -- LineEnd
    line LineCutter = Low -- High
    line KeptLine = LineStart -- LineCut

    # Arc trim: reuse the start and center of the original arc.
    point ArcStart, ArcCut, Bottom, Top
    construction point ArcEnd, Center
    construction arc ArcGuide = ArcStart -- ArcEnd around Center
    line ArcCutter = Bottom -- Top
    arc KeptArc = ArcStart -- ArcCut around Center

    constrain
        LineGuide = (0, 7) -- (28, 7)
        LineCutter = (16, -5) -- (16, 19)
        on LineCut LineGuide
        on LineCut LineCutter

        ArcStart = (72, 0)
        Center = (56, 0)
        ArcGuide.sweep = -180
        ArcCutter = (48, -21) -- (48, 21)
        on ArcCut ArcGuide
        on ArcCut ArcCutter
        # Keep the guide's direction at the shared start.
        angle ArcGuide KeptArc at ArcStart = 0

    render
        construction off
