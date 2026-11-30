// mars_hypr: a private member of a Hyprland class, named once in an explicit instantiation (which may name it) and read through reach().
#pragma once

#pragma GCC visibility push(hidden)

namespace mars_hypr {

#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wnon-template-friend"
    template <typename Name, typename Member>
    struct SPrivate {
        using type = Member;
        friend Member reach(SPrivate);
    };
#pragma GCC diagnostic pop

    template <typename Private, typename Private::type POINTER>
    struct SReach {
        friend typename Private::type reach(Private) {
            return POINTER;
        }
    };

}

#pragma GCC visibility pop
