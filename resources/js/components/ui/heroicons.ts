import { defineAsyncComponent, markRaw, type Component } from 'vue'

/**
 * Resolve a heroicon by its name (`cog-6-tooth`) and variant.
 *
 * The ESM builds (`…/esm/*Icon.js`) are globbed: the package's top-level
 * icon files are CommonJS, whose `module.exports = render` does not arrive as
 * a default export in a lazily globbed chunk — the icon rendered nothing.
 *
 * The icon sets are globbed lazily: one chunk per icon, loaded on first use
 * and cached, so a dynamic icon name (YAML navigation, tenant app icons) does
 * not pull every icon of every set into the main bundle.
 */
export type HeroiconVariant = 'outline' | 'solid' | 'mini' | 'micro'

type Loader = () => Promise<{ default: Component }>

const sets: Record<HeroiconVariant, Record<string, Loader>> = {
    outline: import.meta.glob('/node_modules/@heroicons/vue/24/outline/esm/*Icon.js') as Record<string, Loader>,
    solid: import.meta.glob('/node_modules/@heroicons/vue/24/solid/esm/*Icon.js') as Record<string, Loader>,
    mini: import.meta.glob('/node_modules/@heroicons/vue/20/solid/esm/*Icon.js') as Record<string, Loader>,
    micro: import.meta.glob('/node_modules/@heroicons/vue/16/solid/esm/*Icon.js') as Record<string, Loader>,
}

const folders: Record<HeroiconVariant, string> = {
    outline: '24/outline',
    solid: '24/solid',
    mini: '20/solid',
    micro: '16/solid',
}

const cache = new Map<string, Component | null>()

/**
 * `cog-6-tooth` → `Cog6ToothIcon`. A letter right after a digit is upper
 * case in the heroicons component names (`squares-2x2` → `Squares2X2Icon`,
 * `square-3-stack-3d` → `Square3Stack3DIcon`).
 */
export function heroiconComponentName(name: string): string {
    return (
        name
            .split(/[-_\s]+/)
            .filter(Boolean)
            .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
            .join('')
            .replace(/(\d)([a-z])/g, (_match, digit: string, letter: string) => digit + letter.toUpperCase()) + 'Icon'
    )
}

/**
 * Variant spellings (`o`, `s`, `m`, `c`, `outline`, `solid`, `mini`,
 * `micro`, `20/solid`) to one of the four sets.
 */
export function normalizeHeroiconVariant(variant: string | null | undefined): HeroiconVariant {
    switch ((variant ?? 'outline').toLowerCase()) {
        case 's':
        case 'solid':
        case '24/solid':
            return 'solid'
        case 'm':
        case 'mini':
        case '20/solid':
            return 'mini'
        case 'c':
        case 'micro':
        case '16/solid':
            return 'micro'
        default:
            return 'outline'
    }
}

export function resolveHeroicon(name: string | null | undefined, variant: string | null | undefined = 'outline'): Component | null {
    if (!name) {
        return null
    }

    const set = normalizeHeroiconVariant(variant)
    const key = `${set}:${name}`

    if (cache.has(key)) {
        return cache.get(key) ?? null
    }

    const loader = sets[set][`/node_modules/@heroicons/vue/${folders[set]}/esm/${heroiconComponentName(name)}.js`]
    const component = loader ? markRaw(defineAsyncComponent(loader)) : null
    cache.set(key, component)

    return component
}

/**
 * An icon name as YAML and PHP write it (`heroicons::outline.cog-6-tooth`,
 * `heroicon-o-trash`, or a plain `trash`) to name + variant.
 */
export function parseIconName(icon: string): { name: string; variant: HeroiconVariant } | null {
    const namespaced = icon.match(/^heroicons::(outline|solid|mini|micro)\.(.+)$/)
    if (namespaced) {
        return { name: namespaced[2], variant: normalizeHeroiconVariant(namespaced[1]) }
    }

    const prefixed = icon.match(/^heroicon-([osmc])-(.+)$/)
    if (prefixed) {
        return { name: prefixed[2], variant: normalizeHeroiconVariant(prefixed[1]) }
    }

    const colon = icon.match(/^heroicon:([a-z0-9/]+):(.+)$/)
    if (colon) {
        return { name: colon[2], variant: normalizeHeroiconVariant(colon[1]) }
    }

    if (!icon.includes('::')) {
        return { name: icon, variant: 'outline' }
    }

    return null
}
