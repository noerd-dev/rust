import { inject, provide, type InjectionKey, type Ref } from 'vue'

/**
 * Render context of the base components (theme, field, page chrome): the
 * surrounding detail/page/field provides it; the base components only read.
 * The keys are global symbols so a provider in another bundle chunk matches.
 */

/** The active theme's button size classes (ThemeDefinition::buttonClasses). */
export const BUTTON_THEME_KEY: InjectionKey<Ref<string | null> | string | null> = Symbol.for('noerd.ui.buttonTheme')

/** helpText / translatable / highlighted of the field being rendered. */
export interface FieldLabelContext {
    helpText?: string | null
    translatable?: boolean
    highlighted?: boolean
}
export const FIELD_CONTEXT_KEY: InjectionKey<Ref<FieldLabelContext> | FieldLabelContext> = Symbol.for('noerd.ui.fieldContext')

/** The `saveFailed` flag of the page chrome for the error indicator. */
export const SAVE_FAILED_KEY: InjectionKey<Ref<boolean>> = Symbol.for('noerd.ui.saveFailed')

/** The open state of the surrounding action menu. */
export interface ActionMenuContext {
    open: Ref<boolean>
    close: () => void
}
export const ACTION_MENU_KEY: InjectionKey<ActionMenuContext> = Symbol.for('noerd.ui.actionMenu')

export function provideButtonTheme(classes: Ref<string | null> | string | null): void {
    provide(BUTTON_THEME_KEY, classes)
}

export function provideFieldContext(context: Ref<FieldLabelContext> | FieldLabelContext): void {
    provide(FIELD_CONTEXT_KEY, context)
}

export function provideSaveFailed(flag: Ref<boolean>): void {
    provide(SAVE_FAILED_KEY, flag)
}

export function unwrap<T>(value: Ref<T> | T | undefined): T | undefined {
    return value !== null && typeof value === 'object' && '__v_isRef' in (value as object) ? (value as Ref<T>).value : (value as T | undefined)
}

export function injectButtonTheme(): string | null {
    return unwrap(inject(BUTTON_THEME_KEY, null)) ?? null
}
