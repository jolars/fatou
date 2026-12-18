empty = (;)
single = (; a = 1)
short = (; a = 1, b = 2)
splat = (; existing..., extra = 3)
implicit = (; a, b)
indexed = (;
    first_argument_name = first_argument_value,
    second_argument_name = second_argument_value,
)[:first_argument_name]
commented = (; # notes
    a = 1,
    b = 2,
)

function use_paper_theme!(scale = 0.9)
    set_theme!(; Legend = (;
        titlesize = PAPER_TICK_SIZE,
        labelsize = PAPER_TICK_SIZE,
        markersize = 6,
        orientation = :horizontal,
        framevisible = false,
        padding = (0, 0, 0, 0),
        patchsize = (12, 10),
        colgap = 6,
        rowgap = 2,
    ))
end

function use_paper_theme!(scale = 0.9)
    set_theme!(; Legend = (;
        titlesize = PAPER_TICK_SIZE,
        labelsize = PAPER_TICK_SIZE,
        markersize = 6,
        orientation = :horizontal,
        framevisible = false,
        padding = (0, 0, 0, 0),
        patchsize = (12, 10),
        colgap = 6,
        rowgap = 2,
    ))
end
