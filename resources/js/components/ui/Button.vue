<script setup lang="ts">
import { computed, inject } from 'vue'
import { useOptionalScreen } from '../../composables/useScreen'
import { icons } from '../../runtime/registry'
import { BUTTON_THEME_KEY, unwrap } from './context'
import { parseIconName, resolveHeroicon } from './heroicons'

/**
 * Without an explicit size the button follows the active
 * theme (provided by the rendering detail/page as BUTTON_THEME_KEY, or the
 * `theme` prop holding the theme's button classes); an explicit size wins.
 */
const props = withDefaults(
    defineProps<{
        variant?: string
        size?: 'sm' | 'md' | 'lg' | null
        icon?: string | null
        /** The screen action whose call shows the spinner. */
        loadingTarget?: string | null
        type?: 'button' | 'submit' | 'reset' | null
        /** The button classes of a theme (ThemeDefinition::buttonClasses). */
        theme?: string | null
    }>(),
    { variant: 'primary', size: null, icon: null, loadingTarget: null, type: null, theme: null },
)

const injectedTheme = inject(BUTTON_THEME_KEY, null)
const screen = useOptionalScreen()

const resolvedIcon = computed(() => (props.icon === null && props.variant === 'danger' ? 'trash' : props.icon))

// `control` mirrors the modal panel chrome (close/fullscreen): a bordered
// 32px square with a 16px icon, so header actions sit flush with them.
const isIconOnly = computed(() => props.variant === 'icon' || props.variant === 'control')

const buttonType = computed(() => props.type ?? (props.variant === 'primary' ? 'submit' : 'button'))

const classes = computed(() => {
    let base =
        'my-auto inline-flex cursor-pointer items-center justify-center gap-2 transition focus:outline-hidden focus:ring-2 focus:ring-offset-2 disabled:opacity-25'

    let themeButtonClasses: string | null = null
    if (props.size === null && !isIconOnly.value) {
        themeButtonClasses = props.theme ?? unwrap(injectedTheme) ?? null
    }

    // A theme's buttonClasses may carry its own corner rounding — only then skip the default.
    if (themeButtonClasses === null || !themeButtonClasses.includes('rounded')) {
        base += props.variant === 'pill' ? ' rounded-lg' : ' rounded-sm'
    }

    const size = props.size ?? 'md'
    const sizeClasses =
        themeButtonClasses ??
        (size === 'sm'
            ? isIconOnly.value
                ? 'h-6 w-6'
                : 'h-6 px-2.5 py-1 text-xs'
            : size === 'lg'
              ? isIconOnly.value
                  ? 'h-10 w-10'
                  : 'h-10 px-5 py-2.5 text-base'
              : isIconOnly.value
                ? 'h-8 w-8'
                : 'h-8 px-4 py-1.5 text-sm')

    const variantClasses: Record<string, string> = {
        primary: 'bg-brand-primary! text-brand-primary-text shadow-xs hover:bg-brand-primary/80 focus:ring-brand-border',
        secondary: 'border border-gray-300 bg-brand-secondary! text-brand-secondary-text shadow-xs hover:bg-brand-secondary/80 focus:ring-brand-primary/80',
        danger: 'bg-brand-danger! text-brand-danger-text border border-gray-300 shadow-xs hover:bg-brand-danger/80 focus:ring-red-500',
        pill: 'bg-gray-100 text-gray-700 hover:bg-gray-200 focus:ring-brand-primary/80',
        ghost: 'text-gray-700 hover:bg-gray-100 focus:ring-brand-primary/80',
        icon: 'text-gray-700 hover:bg-gray-100 focus:ring-brand-primary/80',
        control: 'border border-gray-300 text-gray-700 hover:bg-gray-100 focus:ring-brand-primary/80',
    }

    return `${base} ${sizeClasses} ${variantClasses[props.variant] ?? ''}`.trim()
})

const iconSize = computed(() => (props.size === 'sm' || props.variant === 'control' ? 'w-4 h-4' : 'w-5 h-5'))

const iconComponent = computed(() => {
    const icon = resolvedIcon.value
    if (!icon) {
        return null
    }
    if (icons.has(icon)) {
        return icons.get(icon) ?? null
    }
    const parsed = parseIconName(icon)

    return parsed ? resolveHeroicon(parsed.name, parsed.variant) : null
})

const loading = computed(() => !!props.loadingTarget && !!screen?.isLoading(props.loadingTarget))
</script>

<template>
    <button :type="buttonType" :class="classes">
        <svg v-if="loadingTarget && loading" :class="['animate-spin', iconSize]" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24">
            <circle class="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" stroke-width="4"></circle>
            <path
                class="opacity-75"
                fill="currentColor"
                d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z"
            ></path>
        </svg>

        <template v-if="iconComponent">
            <span v-if="loadingTarget" v-show="!loading" class="inline-flex">
                <component :is="iconComponent" :class="iconSize" aria-hidden="true" />
            </span>
            <component :is="iconComponent" v-else :class="iconSize" aria-hidden="true" />
        </template>

        <slot />
    </button>
</template>
