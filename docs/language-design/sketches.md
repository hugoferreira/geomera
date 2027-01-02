# Complete sketch comparison

A and C are design prototypes. B is the selected grammar. The original
column records the source at the audit revision. Each variant gives the
complete sketch in its corresponding grammar.

## bracket.geom

<details>
<summary>Original</summary>

```geomera
sketch bracket
    units mm
    point A, B, C, D
    line AB = A -- B
    line BC = B -- C
    line CD = C -- D
    line DA = D -- A
    circle H
    constrain
        A = origin
        horizontal AB
        vertical BC
        parallel AB CD
        parallel BC DA
        length AB = 80
        length BC = 40
        H.center = midpoint(A, C)
        H.diameter = 10
    render
        dimensions on
        construction off
```

</details>

<details>
<summary>A · Consolidated clauses</summary>

```geomera
sketch bracket
    units mm
    point A, B, C, D
    line AB = A -- B
    line BC = B -- C
    line CD = C -- D
    line DA = D -- A
    circle H
    constrain
        A = origin
        horizontal AB
        vertical BC
        parallel AB CD
        parallel BC DA
        length AB = 80
        length BC = 40
        H.center = midpoint(A, C)
        H.diameter = 10
    render
        dimensions on
        construction off
```

</details>

<details>
<summary>B · Properties and measurement calls</summary>

```geomera
sketch bracket
    units mm
    point A, B, C, D
    line AB = A -- B
    line BC = B -- C
    line CD = C -- D
    line DA = D -- A
    circle H
    constrain
        A = origin
        horizontal AB
        vertical BC
        parallel AB CD
        parallel BC DA
        AB.length = 80
        BC.length = 40
        H.center = midpoint(A, C)
        H.diameter = 10
    render
        dimensions on
        construction off
```

</details>

<details>
<summary>C · Calls throughout</summary>

```geomera
sketch bracket
    units mm
    point A, B, C, D
    line AB = through(A, B)
    line BC = through(B, C)
    line CD = through(C, D)
    line DA = through(D, A)
    circle H
    constrain
        A = origin
        horizontal(AB)
        vertical(BC)
        parallel(AB, CD)
        parallel(BC, DA)
        AB.length = 80
        BC.length = 40
        H.center = midpoint(A, C)
        H.diameter = 10
    render
        dimensions = on
        construction = off
```

</details>

## parametric-bracket.geom

<details>
<summary>Original</summary>

```geomera
sketch parametric_bracket
    param depth = width/2
    param bore = width/6
    param quarter = 90 deg
    param width = 6 cm
    point A, B, C, D
    line AB = A -- B
    line BC = B -- C
    line CD = C -- D
    line DA = D -- A
    circle Hole
    constrain
        A = origin
        angle AB = 0
        angle AB BC = -quarter
        parallel AB CD
        parallel BC DA
        length AB = width
        length BC = depth
        Hole.center = midpoint(A, C)
        Hole.diameter = bore
    render
        dimension length AB below
        dimension length BC right
        dimension Hole.diameter
```

</details>

<details>
<summary>A · Consolidated clauses</summary>

```geomera
sketch parametric_bracket
    param depth = width/2
    param bore = width/6
    param quarter = 90 deg
    param width = 6 cm
    point A, B, C, D
    line AB = A -- B
    line BC = B -- C
    line CD = C -- D
    line DA = D -- A
    circle Hole
    constrain
        A = origin
        angle X AB = 0
        angle AB BC = -quarter
        parallel AB CD
        parallel BC DA
        length AB = width
        length BC = depth
        Hole.center = midpoint(A, C)
        Hole.diameter = bore
    render
        dimension length AB below
        dimension length BC right
        dimension Hole.diameter
```

</details>

<details>
<summary>B · Properties and measurement calls</summary>

```geomera
sketch parametric_bracket
    param depth = width/2
    param bore = width/6
    param quarter = 90 deg
    param width = 6 cm
    point A, B, C, D
    line AB = A -- B
    line BC = B -- C
    line CD = C -- D
    line DA = D -- A
    circle Hole
    constrain
        A = origin
        angle(X, AB) = 0
        angle(AB, BC) = -quarter
        parallel AB CD
        parallel BC DA
        AB.length = width
        BC.length = depth
        Hole.center = midpoint(A, C)
        Hole.diameter = bore
    render
        dimension AB.length below
        dimension BC.length right
        dimension Hole.diameter
```

</details>

<details>
<summary>C · Calls throughout</summary>

```geomera
sketch parametric_bracket
    param depth = width/2
    param bore = width/6
    param quarter = 90 deg
    param width = 6 cm
    point A, B, C, D
    line AB = through(A, B)
    line BC = through(B, C)
    line CD = through(C, D)
    line DA = through(D, A)
    circle Hole
    constrain
        A = origin
        angle(X, AB) = 0
        angle(AB, BC) = -quarter
        parallel(AB, CD)
        parallel(BC, DA)
        AB.length = width
        BC.length = depth
        Hole.center = midpoint(A, C)
        Hole.diameter = bore
    render
        dimension(AB.length, side=below)
        dimension(BC.length, side=right)
        dimension(Hole.diameter)
```

</details>

## rounded-slot.geom

<details>
<summary>Original</summary>

```geomera
sketch rounded_slot
    units mm
    point A, B, C, D
    construction point L, R
    line Top = A -- B
    line Bottom = C -- D
    arc Right = C -- B around R
    arc Left = A -- D around L
    constrain
        A = origin
        angle Top = 0
        length Top = 30
        D = (0, -10)
        angle Bottom = 180
        length Bottom = length Top
        L = midpoint(A, D)
        R = midpoint(B, C)
        tangent Top Right right at B
    render
        dimensions on
```

</details>

<details>
<summary>A · Consolidated clauses</summary>

```geomera
sketch rounded_slot
    units mm
    point A, B, C, D
    construction point L, R
    line Top = A -- B
    line Bottom = C -- D
    arc Right = C -- B around R
    arc Left = A -- D around L
    constrain
        A = origin
        angle X Top = 0
        length Top = 30
        D = (0, -10)
        angle X Bottom = 180
        length Bottom = length Top
        L = midpoint(A, D)
        R = midpoint(B, C)
        tangent Top Right right at B
    render
        dimensions on
```

</details>

<details>
<summary>B · Properties and measurement calls</summary>

```geomera
sketch rounded_slot
    units mm
    point A, B, C, D
    construction point L, R
    line Top = A -- B
    line Bottom = C -- D
    arc Right = C -- B around R
    arc Left = A -- D around L
    constrain
        A = origin
        angle(X, Top) = 0
        Top.length = 30
        D = (0, -10)
        angle(X, Bottom) = 180
        Bottom.length = Top.length
        L = midpoint(A, D)
        R = midpoint(B, C)
        tangent Top Right right at B
    render
        dimensions on
```

</details>

<details>
<summary>C · Calls throughout</summary>

```geomera
sketch rounded_slot
    units mm
    point A, B, C, D
    construction point L, R
    line Top = through(A, B)
    line Bottom = through(C, D)
    arc Right = through(C, B, R)
    arc Left = through(A, D, L)
    constrain
        A = origin
        angle(X, Top) = 0
        Top.length = 30
        D = (0, -10)
        angle(X, Bottom) = 180
        Bottom.length = Top.length
        L = midpoint(A, D)
        R = midpoint(B, C)
        tangent(Top, Right, side=right, at=B)
    render
        dimensions = on
```

</details>

## slotted-flange.geom

<details>
<summary>Original</summary>

```geomera
sketch slotted_flange
    units mm
    point A, B, C, D, E, F, G, H
    construction point L, R, U, V
    line Base = A -- B
    line Top = C -- D
    arc Right = B -- C around R
    arc Left = D -- A around L
    line SlotBase = E -- F
    line SlotTop = G -- H
    arc SlotRight = F -- G around V
    arc SlotLeft = H -- E around U
    construction line Center = L --- R
    circle MountL, MountR
    constrain
        Base = (0, 0) -- (62, 0)
        Top = (62, 42) -- (0, 42)
        R = midpoint(B, C)
        L = midpoint(D, A)
        SlotBase = (26, 16) -- (36, 16)
        SlotTop = (36, 26) -- (26, 26)
        V = midpoint(F, G)
        U = midpoint(H, E)
        MountL.center = (8, 21)
        MountR.center = (54, 21)
        MountL.diameter = 12
        MountR.diameter = MountL.diameter
    render
        construction on
        hatch Base angle 45 spacing 2.5
        dimension length Top above
        dimension length SlotBase below
        dimension Left.radius
        dimension Right.radius
        dimension MountL.diameter
        dimension MountR.diameter
```

</details>

<details>
<summary>A · Consolidated clauses</summary>

```geomera
sketch slotted_flange
    units mm
    point A, B, C, D, E, F, G, H
    construction point L, R, U, V
    line Base = A -- B
    line Top = C -- D
    arc Right = B -- C around R
    arc Left = D -- A around L
    line SlotBase = E -- F
    line SlotTop = G -- H
    arc SlotRight = F -- G around V
    arc SlotLeft = H -- E around U
    construction line Center = L --- R
    circle MountL, MountR
    constrain
        Base = (0, 0) -- (62, 0)
        Top = (62, 42) -- (0, 42)
        R = midpoint(B, C)
        L = midpoint(D, A)
        SlotBase = (26, 16) -- (36, 16)
        SlotTop = (36, 26) -- (26, 26)
        V = midpoint(F, G)
        U = midpoint(H, E)
        MountL.center = (8, 21)
        MountR.center = (54, 21)
        MountL.diameter = 12
        MountR.diameter = MountL.diameter
    render
        construction on
        hatch Base angle 45 spacing 2.5
        dimension length Top above
        dimension length SlotBase below
        dimension Left.radius
        dimension Right.radius
        dimension MountL.diameter
        dimension MountR.diameter
```

</details>

<details>
<summary>B · Properties and measurement calls</summary>

```geomera
sketch slotted_flange
    units mm
    point A, B, C, D, E, F, G, H
    construction point L, R, U, V
    line Base = A -- B
    line Top = C -- D
    arc Right = B -- C around R
    arc Left = D -- A around L
    line SlotBase = E -- F
    line SlotTop = G -- H
    arc SlotRight = F -- G around V
    arc SlotLeft = H -- E around U
    construction line Center = L --- R
    circle MountL, MountR
    constrain
        Base = (0, 0) -- (62, 0)
        Top = (62, 42) -- (0, 42)
        R = midpoint(B, C)
        L = midpoint(D, A)
        SlotBase = (26, 16) -- (36, 16)
        SlotTop = (36, 26) -- (26, 26)
        V = midpoint(F, G)
        U = midpoint(H, E)
        MountL.center = (8, 21)
        MountR.center = (54, 21)
        MountL.diameter = 12
        MountR.diameter = MountL.diameter
    render
        construction on
        hatch Base angle 45 spacing 2.5
        dimension Top.length above
        dimension SlotBase.length below
        dimension Left.radius
        dimension Right.radius
        dimension MountL.diameter
        dimension MountR.diameter
```

</details>

<details>
<summary>C · Calls throughout</summary>

```geomera
sketch slotted_flange
    units mm
    point A, B, C, D, E, F, G, H
    construction point L, R, U, V
    line Base = through(A, B)
    line Top = through(C, D)
    arc Right = through(B, C, R)
    arc Left = through(D, A, L)
    line SlotBase = through(E, F)
    line SlotTop = through(G, H)
    arc SlotRight = through(F, G, V)
    arc SlotLeft = through(H, E, U)
    construction line Center = through(L, R) dashed
    circle MountL, MountR
    constrain
        Base = through((0, 0), (62, 0))
        Top = through((62, 42), (0, 42))
        R = midpoint(B, C)
        L = midpoint(D, A)
        SlotBase = through((26, 16), (36, 16))
        SlotTop = through((36, 26), (26, 26))
        V = midpoint(F, G)
        U = midpoint(H, E)
        MountL.center = (8, 21)
        MountR.center = (54, 21)
        MountL.diameter = 12
        MountR.diameter = MountL.diameter
    render
        construction = on
        hatch(Base, angle=45, spacing=2.5)
        dimension(Top.length, side=above)
        dimension(SlotBase.length, side=below)
        dimension(Left.radius)
        dimension(Right.radius)
        dimension(MountL.diameter)
        dimension(MountR.diameter)
```

</details>

## trim-with-guides.geom

<details>
<summary>Original</summary>

```geomera
sketch trim_with_guides
    # Straight trim: use the crossing as the kept segment's endpoint.
    point LineStart, Low, High
    construction point LineEnd
    construction line LineGuide = LineStart -- LineEnd
    line LineCutter = Low -- High
    point LineCut = intersection(LineGuide, LineCutter)
    line KeptLine = LineGuide from LineStart to LineCut

    # Arc trim: the guide supplies the kept arc's center and direction.
    point ArcStart, Bottom, Top
    construction point ArcEnd, Center
    construction arc ArcGuide = ArcStart -- ArcEnd around Center
    line ArcCutter = Bottom -- Top
    point ArcCut = intersection(ArcGuide, ArcCutter)
    arc KeptArc = ArcGuide from ArcStart to ArcCut

    constrain
        LineGuide = (0, 7) -- (28, 7)
        LineCutter = (16, -5) -- (16, 19)

        ArcStart = (72, 0)
        Center = (56, 0)
        ArcEnd = (40, 0)
        ArcCutter = (48, -21) -- (48, 21)

    render
        construction off
```

</details>

<details>
<summary>A · Consolidated clauses</summary>

```geomera
sketch trim_with_guides
    # Straight trim: use the crossing as the kept segment's endpoint.
    point LineStart, Low, High
    construction point LineEnd
    construction line LineGuide = LineStart -- LineEnd
    line LineCutter = Low -- High
    point LineCut = intersection(LineGuide, LineCutter)
    line KeptLine = LineGuide from LineStart to LineCut

    # Arc trim: the guide supplies the kept arc's center and direction.
    point ArcStart, Bottom, Top
    construction point ArcEnd, Center
    construction arc ArcGuide = ArcStart -- ArcEnd around Center
    line ArcCutter = Bottom -- Top
    point ArcCut = intersection(ArcGuide, ArcCutter)
    arc KeptArc = ArcGuide from ArcStart to ArcCut

    constrain
        LineGuide = (0, 7) -- (28, 7)
        LineCutter = (16, -5) -- (16, 19)

        ArcStart = (72, 0)
        Center = (56, 0)
        ArcEnd = (40, 0)
        ArcCutter = (48, -21) -- (48, 21)

    render
        construction off
```

</details>

<details>
<summary>B · Properties and measurement calls</summary>

```geomera
sketch trim_with_guides
    # Straight trim: use the crossing as the kept segment's endpoint.
    point LineStart, Low, High
    construction point LineEnd
    construction line LineGuide = LineStart -- LineEnd
    line LineCutter = Low -- High
    point LineCut = intersection(LineGuide, LineCutter)
    line KeptLine = LineGuide from LineStart to LineCut

    # Arc trim: the guide supplies the kept arc's center and direction.
    point ArcStart, Bottom, Top
    construction point ArcEnd, Center
    construction arc ArcGuide = ArcStart -- ArcEnd around Center
    line ArcCutter = Bottom -- Top
    point ArcCut = intersection(ArcGuide, ArcCutter)
    arc KeptArc = ArcGuide from ArcStart to ArcCut

    constrain
        LineGuide = (0, 7) -- (28, 7)
        LineCutter = (16, -5) -- (16, 19)

        ArcStart = (72, 0)
        Center = (56, 0)
        ArcEnd = (40, 0)
        ArcCutter = (48, -21) -- (48, 21)

    render
        construction off
```

</details>

<details>
<summary>C · Calls throughout</summary>

```geomera
sketch trim_with_guides
    # Straight trim: use the crossing as the kept segment's endpoint.
    point LineStart, Low, High
    construction point LineEnd
    construction line LineGuide = through(LineStart, LineEnd)
    line LineCutter = through(Low, High)
    point LineCut = intersection(LineGuide, LineCutter)
    line KeptLine = span(LineGuide, LineStart, LineCut)

    # Arc trim: the guide supplies the kept arc's center and direction.
    point ArcStart, Bottom, Top
    construction point ArcEnd, Center
    construction arc ArcGuide = through(ArcStart, ArcEnd, Center)
    line ArcCutter = through(Bottom, Top)
    point ArcCut = intersection(ArcGuide, ArcCutter)
    arc KeptArc = span(ArcGuide, ArcStart, ArcCut)

    constrain
        LineGuide = through((0, 7), (28, 7))
        LineCutter = through((16, -5), (16, 19))

        ArcStart = (72, 0)
        Center = (56, 0)
        ArcEnd = (40, 0)
        ArcCutter = through((48, -21), (48, 21))

    render
        construction = off
```

</details>

## extend-arc-to-path.geom

<details>
<summary>Original</summary>

```geomera
sketch extend_arc_to_path
    point A, B, U, V
    construction point O
    construction arc Guide = A -- B around O
    point Hit = extended(Guide, Boundary)
    arc Tail = B -- Hit
    line Boundary = U -- V

    constrain
        O = origin
        A = (10, 0)
        Guide.sweep = -90
        Boundary = (-6, -10) -- (-6, 10)
        continue Tail Guide

    render
        construction on
        dimension Tail.sweep
```

</details>

<details>
<summary>A · Consolidated clauses</summary>

```geomera
sketch extend_arc_to_path
    point A, B, U, V
    construction point O
    construction arc Guide = A -- B around O
    point Hit = extended(Guide, Boundary)
    arc Tail = B -- Hit
    line Boundary = U -- V

    constrain
        O = origin
        A = (10, 0)
        Guide.sweep = -90
        Boundary = (-6, -10) -- (-6, 10)
        continue Tail Guide

    render
        construction on
        dimension Tail.sweep
```

</details>

<details>
<summary>B · Properties and measurement calls</summary>

```geomera
sketch extend_arc_to_path
    point A, B, U, V
    construction point O
    construction arc Guide = A -- B around O
    point Hit = extended(Guide, Boundary)
    arc Tail = B -- Hit
    line Boundary = U -- V

    constrain
        O = origin
        A = (10, 0)
        Guide.sweep = -90
        Boundary = (-6, -10) -- (-6, 10)
        continue Tail Guide

    render
        construction on
        dimension Tail.sweep
```

</details>

<details>
<summary>C · Calls throughout</summary>

```geomera
sketch extend_arc_to_path
    point A, B, U, V
    construction point O
    construction arc Guide = through(A, B, O)
    point Hit = extended(Guide, Boundary)
    arc Tail = through(B, Hit)
    line Boundary = through(U, V)

    constrain
        O = origin
        A = (10, 0)
        Guide.sweep = -90
        Boundary = through((-6, -10), (-6, 10))
        continue(Tail, Guide)

    render
        construction = on
        dimension(Tail.sweep)
```

</details>

## clearance-bounds.geom

<details>
<summary>Original</summary>

```geomera
sketch clearance_bounds
    units mm
    param min_span = 12
    param max_span = 24
    point A, B, P
    line Rail = A -- B
    circle Hole
    constrain
        A = origin
        horizontal Rail
        length Rail >= min_span
        length Rail <= max_span
        P.x = 8
        left P of Rail
        Hole.center = P
        Hole.radius = 2
        gap Rail Hole left >= 3
        length Rail = 18
        P.y = 5
    render
        dimensions on
```

</details>

<details>
<summary>A · Consolidated clauses</summary>

```geomera
sketch clearance_bounds
    units mm
    param min_span = 12
    param max_span = 24
    point A, B, P
    line Rail = A -- B
    circle Hole
    constrain
        A = origin
        horizontal Rail
        length Rail >= min_span
        length Rail <= max_span
        P.x = 8
        left P of Rail
        Hole.center = P
        Hole.radius = 2
        gap Rail Hole left >= 3
        length Rail = 18
        P.y = 5
    render
        dimensions on
```

</details>

<details>
<summary>B · Properties and measurement calls</summary>

```geomera
sketch clearance_bounds
    units mm
    param min_span = 12
    param max_span = 24
    point A, B, P
    line Rail = A -- B
    circle Hole
    constrain
        A = origin
        horizontal Rail
        Rail.length >= min_span
        Rail.length <= max_span
        P.x = 8
        left P of Rail
        Hole.center = P
        Hole.radius = 2
        gap(Rail, Hole, left) >= 3
        Rail.length = 18
        P.y = 5
    render
        dimensions on
```

</details>

<details>
<summary>C · Calls throughout</summary>

```geomera
sketch clearance_bounds
    units mm
    param min_span = 12
    param max_span = 24
    point A, B, P
    line Rail = through(A, B)
    circle Hole
    constrain
        A = origin
        horizontal(Rail)
        Rail.length >= min_span
        Rail.length <= max_span
        P.x = 8
        left(P, Rail)
        Hole.center = P
        Hole.radius = 2
        gap(Rail, Hole, left) >= 3
        Rail.length = 18
        P.y = 5
    render
        dimensions = on
```

</details>

## contact-angle.geom

<details>
<summary>Original</summary>

```geomera
sketch contact_angle
    units mm
    point A, B, O, L, R, P
    arc Cap = A -- B around O
    line Edge = L -- R
    constrain
        Cap = (16, 0) -- (0, 16) around (0, 0)
        Cap.sweep = 270
        Edge = (-24, 0) -- (-7, 0)
        P = (-16, 0)
        angle Edge Cap at P >= -100
        angle Edge Cap at P <= -80
    render
        dimension angle Edge Cap at P
```

</details>

<details>
<summary>A · Consolidated clauses</summary>

```geomera
sketch contact_angle
    units mm
    point A, B, O, L, R, P
    arc Cap = A -- B around O
    line Edge = L -- R
    constrain
        Cap = (16, 0) -- (0, 16) around (0, 0)
        Cap.sweep = 270
        Edge = (-24, 0) -- (-7, 0)
        P = (-16, 0)
        angle Edge Cap at P >= -100
        angle Edge Cap at P <= -80
    render
        dimension angle Edge Cap at P
```

</details>

<details>
<summary>B · Properties and measurement calls</summary>

```geomera
sketch contact_angle
    units mm
    point A, B, O, L, R, P
    arc Cap = A -- B around O
    line Edge = L -- R
    constrain
        Cap = (16, 0) -- (0, 16) around (0, 0)
        Cap.sweep = 270
        Edge = (-24, 0) -- (-7, 0)
        P = (-16, 0)
        angle(Edge, Cap, P) >= -100
        angle(Edge, Cap, P) <= -80
    render
        dimension angle(Edge, Cap, P)
```

</details>

<details>
<summary>C · Calls throughout</summary>

```geomera
sketch contact_angle
    units mm
    point A, B, O, L, R, P
    arc Cap = through(A, B, O)
    line Edge = through(L, R)
    constrain
        Cap = through((16, 0), (0, 16), (0, 0))
        Cap.sweep = 270
        Edge = through((-24, 0), (-7, 0))
        P = (-16, 0)
        angle(Edge, Cap, P) >= -100
        angle(Edge, Cap, P) <= -80
    render
        dimension(angle(Edge, Cap, P))
```

</details>

## reference-measurements.geom

<details>
<summary>Original</summary>

```geomera
sketch reference_measurements
    units mm
    reference span = length Base
    reference material = area Base
    reference boundary = perimeter Base
    point A, B, C, D
    line Base = A -- B
    line Right = B -- C
    line Top = C -- D
    line Left = D -- A
    circle Bore
    constrain
        A = origin
        B = (30, 0)
        C = (30, 16)
        D = (0, 16)
        Bore = (15, 8) radius 4
    render
        dimension span below
        hatch Base spacing 2
```

</details>

<details>
<summary>A · Consolidated clauses</summary>

```geomera
sketch reference_measurements
    units mm
    reference span = length Base
    reference material = area Base
    reference boundary = perimeter Base
    point A, B, C, D
    line Base = A -- B
    line Right = B -- C
    line Top = C -- D
    line Left = D -- A
    circle Bore
    constrain
        A = origin
        B = (30, 0)
        C = (30, 16)
        D = (0, 16)
        Bore = (15, 8) radius 4
    render
        dimension span below
        hatch Base spacing 2
```

</details>

<details>
<summary>B · Properties and measurement calls</summary>

```geomera
sketch reference_measurements
    units mm
    reference span = Base.length
    reference material = area(Base)
    reference boundary = perimeter(Base)
    point A, B, C, D
    line Base = A -- B
    line Right = B -- C
    line Top = C -- D
    line Left = D -- A
    circle Bore
    constrain
        A = origin
        B = (30, 0)
        C = (30, 16)
        D = (0, 16)
        Bore = (15, 8) radius 4
    render
        dimension (span) below
        hatch Base spacing 2
```

</details>

<details>
<summary>C · Calls throughout</summary>

```geomera
sketch reference_measurements
    units mm
    reference span = Base.length
    reference material = area(Base)
    reference boundary = perimeter(Base)
    point A, B, C, D
    line Base = through(A, B)
    line Right = through(B, C)
    line Top = through(C, D)
    line Left = through(D, A)
    circle Bore
    constrain
        A = origin
        B = (30, 0)
        C = (30, 16)
        D = (0, 16)
        Bore = disk((15, 8), 4)
    render
        dimension(span, side=below)
        hatch(Base, spacing=2)
```

</details>

## rigid-bracket.geom

<details>
<summary>Original</summary>

```geomera
sketch rigid_bracket
    units mm
    point A, B, C, D
    line AB = A -- B
    line BC = B -- C
    line CD = C -- D
    line DA = D -- A
    circle H
    constrain
        rigid
            A = (0, 0)
            B = (20, 0)
            C = (20, 10)
            D = (0, 10)
            H.center = (10, 5)
            H.radius = 2
        A = origin
        angle AB = -30
    render
        dimensions on
```

</details>

<details>
<summary>A · Consolidated clauses</summary>

```geomera
sketch rigid_bracket
    units mm
    point A, B, C, D
    line AB = A -- B
    line BC = B -- C
    line CD = C -- D
    line DA = D -- A
    circle H
    constrain
        rigid
            A = (0, 0)
            B = (20, 0)
            C = (20, 10)
            D = (0, 10)
            H.center = (10, 5)
            H.radius = 2
        A = origin
        angle X AB = -30
    render
        dimensions on
```

</details>

<details>
<summary>B · Properties and measurement calls</summary>

```geomera
sketch rigid_bracket
    units mm
    point A, B, C, D
    line AB = A -- B
    line BC = B -- C
    line CD = C -- D
    line DA = D -- A
    circle H
    constrain
        rigid
            A = (0, 0)
            B = (20, 0)
            C = (20, 10)
            D = (0, 10)
            H.center = (10, 5)
            H.radius = 2
        A = origin
        angle(X, AB) = -30
    render
        dimensions on
```

</details>

<details>
<summary>C · Calls throughout</summary>

```geomera
sketch rigid_bracket
    units mm
    point A, B, C, D
    line AB = through(A, B)
    line BC = through(B, C)
    line CD = through(C, D)
    line DA = through(D, A)
    circle H
    constrain
        rigid
            A = (0, 0)
            B = (20, 0)
            C = (20, 10)
            D = (0, 10)
            H.center = (10, 5)
            H.radius = 2
        A = origin
        angle(X, AB) = -30
    render
        dimensions = on
```

</details>

## elliptic-trim.geom

<details>
<summary>Original</summary>

```geomera
sketch elliptic_trim
    units mm
    point O, A, B
    construction ellipse Guide = O axes A B
    ellipse Rim = Guide from A to B
    line Base = O -- A
    line Side = B -- O
    reference material = area Rim
    reference turn = Rim.sweep
    constrain
        O = origin
        A = (4, 0)
        B = (0, 2)
        Rim.sweep = -90
    render
        hatch Rim spacing 0.25 angle 0
```

</details>

<details>
<summary>A · Consolidated clauses</summary>

```geomera
sketch elliptic_trim
    units mm
    point O, A, B
    construction ellipse Guide = O axes A B
    ellipse Rim = Guide from A to B
    line Base = O -- A
    line Side = B -- O
    reference material = area Rim
    reference turn = Rim.sweep
    constrain
        O = origin
        A = (4, 0)
        B = (0, 2)
        Rim.sweep = -90
    render
        hatch Rim spacing 0.25 angle 0
```

</details>

<details>
<summary>B · Properties and measurement calls</summary>

```geomera
sketch elliptic_trim
    units mm
    point O, A, B
    construction ellipse Guide = O axes A B
    ellipse Rim = Guide from A to B
    line Base = O -- A
    line Side = B -- O
    reference material = area(Rim)
    reference turn = Rim.sweep
    constrain
        O = origin
        A = (4, 0)
        B = (0, 2)
        Rim.sweep = -90
    render
        hatch Rim spacing 0.25 angle 0
```

</details>

<details>
<summary>C · Calls throughout</summary>

```geomera
sketch elliptic_trim
    units mm
    point O, A, B
    construction ellipse Guide = axes(O, A, B)
    ellipse Rim = span(Guide, A, B)
    line Base = through(O, A)
    line Side = through(B, O)
    reference material = area(Rim)
    reference turn = Rim.sweep
    constrain
        O = origin
        A = (4, 0)
        B = (0, 2)
        Rim.sweep = -90
    render
        hatch(Rim, spacing=0.25, angle=0)
```

</details>

## rational-quarter-circle.geom

<details>
<summary>Original</summary>

```geomera
sketch rational_quarter_circle
    units mm
    param w = 0.7071067811865476
    point O, A, B, C, P
    spline Rim = controls A, B, C degree 2 weights 1, w, 1 knots 0, 0, 0, 1, 1, 1
    line Base = O -- A
    line Side = C -- O
    reference material = area Rim
    reference outline = perimeter Rim
    constrain
        O = origin
        A = (2, 0)
        B = (2, 2)
        C = (0, 2)
        on P Rim at 0.5
    render
        hatch Rim angle 0 spacing 0.25
```

</details>

<details>
<summary>A · Consolidated clauses</summary>

```geomera
sketch rational_quarter_circle
    units mm
    param w = 0.7071067811865476
    point O, A, B, C, P
    spline Rim = controls A, B, C degree 2 weights 1, w, 1 knots 0, 0, 0, 1, 1, 1
    line Base = O -- A
    line Side = C -- O
    reference material = area Rim
    reference outline = perimeter Rim
    constrain
        O = origin
        A = (2, 0)
        B = (2, 2)
        C = (0, 2)
        on P Rim at 0.5
    render
        hatch Rim angle 0 spacing 0.25
```

</details>

<details>
<summary>B · Properties and measurement calls</summary>

```geomera
sketch rational_quarter_circle
    units mm
    param w = 0.7071067811865476
    point O, A, B, C, P
    spline Rim = controls A, B, C degree 2 weights 1, w, 1 knots 0, 0, 0, 1, 1, 1
    line Base = O -- A
    line Side = C -- O
    reference material = area(Rim)
    reference outline = perimeter(Rim)
    constrain
        O = origin
        A = (2, 0)
        B = (2, 2)
        C = (0, 2)
        on P Rim at 0.5
    render
        hatch Rim angle 0 spacing 0.25
```

</details>

<details>
<summary>C · Calls throughout</summary>

```geomera
sketch rational_quarter_circle
    units mm
    param w = 0.7071067811865476
    point O, A, B, C, P
    spline Rim = rational(controls=(A, B, C), degree=2, weights=(1, w, 1), knots=(0, 0, 0, 1, 1, 1))
    line Base = through(O, A)
    line Side = through(C, O)
    reference material = area(Rim)
    reference outline = perimeter(Rim)
    constrain
        O = origin
        A = (2, 0)
        B = (2, 2)
        C = (0, 2)
        on(P, Rim, at=0.5)
    render
        hatch(Rim, angle=0, spacing=0.25)
```

</details>

## stepped-section.geom

<details>
<summary>Original</summary>

```geomera
sketch stepped_section
    units mm
    point A, B, C, D, E, F, G, H, I, J, K, L
    construction point AxisStart, AxisEnd
    line Shoulder = A -- B
    line Step = B -- C
    line Base = C -- D
    line End = D -- E
    line Top = E -- F
    line Lip = F -- G
    line Neck = G -- H
    line EntryTop = H -- I
    line BoreTop = I -- J
    line BoreEnd = J -- K
    line BoreBase = K -- L
    line EntryBase = L -- A
    constrain
        A = (0, -13)
        B = (20, -13)
        C = (20, -20)
        D = (42, -20)
        E = (42, 20)
        F = (20, 20)
        G = (20, 13)
        H = (0, 13)
        I = (0, 5)
        J = (37, 5)
        K = (37, -5)
        L = (0, -5)
        AxisStart = (-4, 0)
        AxisEnd = (46, 0)
    render
        hatch Base angle 45 spacing 2.4
        centerline AxisStart AxisEnd
        dimension diameter A H along Y left 12
        dimension diameter D E right 11
        dimension projection A D along X below 16
```

</details>

<details>
<summary>A · Consolidated clauses</summary>

```geomera
sketch stepped_section
    units mm
    point A, B, C, D, E, F, G, H, I, J, K, L
    construction point AxisStart, AxisEnd
    line Shoulder = A -- B
    line Step = B -- C
    line Base = C -- D
    line End = D -- E
    line Top = E -- F
    line Lip = F -- G
    line Neck = G -- H
    line EntryTop = H -- I
    line BoreTop = I -- J
    line BoreEnd = J -- K
    line BoreBase = K -- L
    line EntryBase = L -- A
    constrain
        A = (0, -13)
        B = (20, -13)
        C = (20, -20)
        D = (42, -20)
        E = (42, 20)
        F = (20, 20)
        G = (20, 13)
        H = (0, 13)
        I = (0, 5)
        J = (37, 5)
        K = (37, -5)
        L = (0, -5)
        AxisStart = (-4, 0)
        AxisEnd = (46, 0)
    render
        hatch Base angle 45 spacing 2.4
        centerline AxisStart AxisEnd
        dimension diameter A H along Y left 12
        dimension diameter D E right 11
        dimension projection A D along X below 16
```

</details>

<details>
<summary>B · Properties and measurement calls</summary>

```geomera
sketch stepped_section
    units mm
    point A, B, C, D, E, F, G, H, I, J, K, L
    construction point AxisStart, AxisEnd
    line Shoulder = A -- B
    line Step = B -- C
    line Base = C -- D
    line End = D -- E
    line Top = E -- F
    line Lip = F -- G
    line Neck = G -- H
    line EntryTop = H -- I
    line BoreTop = I -- J
    line BoreEnd = J -- K
    line BoreBase = K -- L
    line EntryBase = L -- A
    constrain
        A = (0, -13)
        B = (20, -13)
        C = (20, -20)
        D = (42, -20)
        E = (42, 20)
        F = (20, 20)
        G = (20, 13)
        H = (0, 13)
        I = (0, 5)
        J = (37, 5)
        K = (37, -5)
        L = (0, -5)
        AxisStart = (-4, 0)
        AxisEnd = (46, 0)
    render
        hatch Base angle 45 spacing 2.4
        centerline AxisStart AxisEnd
        dimension diameter(A, H, Y) left 12
        dimension diameter(D, E) right 11
        dimension projection(A, D, X) below 16
```

</details>

<details>
<summary>C · Calls throughout</summary>

```geomera
sketch stepped_section
    units mm
    point A, B, C, D, E, F, G, H, I, J, K, L
    construction point AxisStart, AxisEnd
    line Shoulder = through(A, B)
    line Step = through(B, C)
    line Base = through(C, D)
    line End = through(D, E)
    line Top = through(E, F)
    line Lip = through(F, G)
    line Neck = through(G, H)
    line EntryTop = through(H, I)
    line BoreTop = through(I, J)
    line BoreEnd = through(J, K)
    line BoreBase = through(K, L)
    line EntryBase = through(L, A)
    constrain
        A = (0, -13)
        B = (20, -13)
        C = (20, -20)
        D = (42, -20)
        E = (42, 20)
        F = (20, 20)
        G = (20, 13)
        H = (0, 13)
        I = (0, 5)
        J = (37, 5)
        K = (37, -5)
        L = (0, -5)
        AxisStart = (-4, 0)
        AxisEnd = (46, 0)
    render
        hatch(Base, angle=45, spacing=2.4)
        centerline(AxisStart, AxisEnd)
        dimension(diameter(A, H, Y), side=left, offset=12)
        dimension(diameter(D, E), side=right, offset=11)
        dimension(projection(A, D, X), side=below, offset=16)
```

</details>
