import { usePage } from '@inertiajs/vue3'

let fallback: Record<string, string> = {}

/**
 * Seed the translations outside an Inertia page (tests).
 */
export function setTranslations(translations: Record<string, string>): void {
    fallback = translations
}

function translations(): Record<string, string> {
    try {
        const page = usePage()
        const shared = (page?.props as any)?.noerdTranslations

        if (shared && typeof shared === 'object') {
            fallback = shared
        }
    } catch {
        // outside a component setup: the last known table
    }

    return fallback
}

/**
 * Laravel's __(): English text as key, `:name` replacements.
 */
export function __(key: string | null | undefined, replace: Record<string, string | number> = {}): string {
    if (key === null || key === undefined) {
        return ''
    }

    let line = translations()[key] ?? key

    for (const [name, value] of Object.entries(replace)) {
        line = line
            .replaceAll(`:${name}`, String(value))
            .replaceAll(`:${name.charAt(0).toUpperCase()}${name.slice(1)}`, String(value).charAt(0).toUpperCase() + String(value).slice(1))
    }

    return line
}

/**
 * Laravel's trans_choice() for the simple `one|many` form.
 */
export function transChoice(key: string, count: number, replace: Record<string, string | number> = {}): string {
    const parts = __(key, { ...replace, count }).split('|')

    return parts.length > 1 && count !== 1 ? parts[1] : parts[0]
}
