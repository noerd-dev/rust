<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, useSlots } from 'vue'
import { useModalContext } from '@noerd/modal-vue'
import { useScreen } from '../../composables/useScreen'
import { providePageChrome, usePageChrome, type PageChromeState } from '../../composables/usePageChrome'
import { isEditableElement, useShortcut } from '../../composables/useKeyboard'
import { bus, type EventParams } from '../../runtime/bus'
import { provideButtonTheme, provideSaveFailed } from '../ui/context'
import DetailActions from './DetailActions.vue'
import { providePositionContext } from './positions/types'
import ObjectAccessDenied from './ObjectAccessDenied.vue'
import type { PageChrome } from './types'

/**
 * The chrome of every page/detail — header, scroll body with
 * the YAML detail actions, footer, the save/delete shortcuts and the outcome
 * of a save (tabs with errors, the "not saved" hint). An embedded detail
 * renders its body only: the hosting page owns the chrome.
 */
const props = withDefaults(
    defineProps<{
        /** The chrome data (screen.props.page by default). */
        chrome?: PageChrome | null
        /** Render the YAML `actions:` bar at the top of the body. */
        detailActions?: boolean
        /** Vertical body padding of detail/page bodies (lists bring their own); the chrome decides by default. */
        bodyPadding?: boolean | null
    }>(),
    { chrome: null, detailActions: true, bodyPadding: null },
)

const screen = useScreen()
const slots = useSlots()
const modalContext = useModalContext()
const parentPage = usePageChrome()

const page = computed<PageChrome>(() => props.chrome ?? (screen.props.value.page as PageChrome))
const embedded = computed(() => !!page.value?.embedded)
const disableModal = computed(() => !!page.value?.disableModal)

const isNestedPage = parentPage !== null
const isModal = !isNestedPage && !!modalContext?.isModal

// @entangle('currentTab'): the tab lives in the screen state (and its ?tab URL binding).
const currentTab = computed<number>({
    get: () => Number(screen.state.currentTab ?? 1) || 1,
    set: (tab) => screen.set('currentTab', tab),
})
const errorTabs = ref<number[]>([])
const saveFailed = ref(false)
const root = ref<HTMLElement | null>(null)

const chromeState: PageChromeState = {
    currentTab,
    errorTabs,
    saveFailed,
    isModal,
    isNestedPage,
    selectTab: (tab: number) => {
        currentTab.value = tab
    },
}

// An embedded detail shares the tab state of its hosting page.
providePageChrome(embedded.value && parentPage ? parentPage : chromeState)
provideSaveFailed(embedded.value && parentPage ? parentPage.saveFailed : saveFailed)
provideButtonTheme(computed(() => page.value?.buttonClasses ?? null))
// A module's position block (positions.* components) follows the page theme and the tenant currency.
providePositionContext(computed(() => page.value?.positions ?? null))

const ownsChrome = computed(() => !embedded.value)

const rootClass = computed(() => {
    if (embedded.value) {
        return ''
    }

    const classes = ['flex flex-col']
    if (disableModal.value) {
        classes.push('-mx-(--noerd-page-inset)')

        return classes.join(' ')
    }

    if (isModal) {
        const fullscreen = modalContext?.modalFullscreen.value ?? false
        classes.push(
            '-m-6 -mt-12 flex flex-col max-h-[calc(100dvh-64px)] transition-[min-height,max-height] duration-200 ease-out ' +
                (modalContext?.isRight ? 'sm:max-h-[calc(100dvh)]' : fullscreen ? 'sm:min-h-[100dvh] sm:max-h-[100dvh]' : 'sm:min-h-0 sm:max-h-[calc(100dvh-7rem)]'),
        )
    } else if (!isNestedPage) {
        classes.push(
            'h-[calc(100dvh_-_2.9375rem_-_var(--banner-height,0px)_-_var(--impersonation-banner-height,0px)_-_var(--environment-banner-height,0px))]',
        )
    }

    return classes.join(' ')
})

const bodyClass = computed(() => {
    const padded = props.bodyPadding ?? page.value?.bodyPadding ?? true
    const stretched = page.value?.hasCurrentTab ?? true

    return 'flex-1 min-h-0 px-6 [--noerd-page-inset:1.5rem] overflow-y-auto' + (padded ? ' pt-6 pb-8' : '') + (stretched ? ' flex flex-col' : '')
})

/**
 * Whether an event of the screen `sourceId` belongs to this page: the page
 * itself or a screen rendered inside it whose closest page is this one —
 * the listener stops there.
 */
function ownsEvent(sourceId: string | undefined): boolean {
    if (!sourceId || !root.value) {
        return false
    }
    if (sourceId === screen.id) {
        return true
    }

    const source = root.value.querySelector(`[data-noerd-screen="${CSS.escape(sourceId)}"]`)

    return !!source && source.closest('[data-noerd-page]') === root.value
}

function revealFirstError(): void {
    const error = Array.from(root.value?.querySelectorAll<HTMLElement>('[data-noerd-field-error]') ?? []).find((element) => {
        const panel = element.closest<HTMLElement>('[data-noerd-tab-panel]')

        return !panel || Number(panel.dataset.noerdTabPanel) === Number(currentTab.value)
    })

    error?.scrollIntoView({ block: 'center', behavior: 'smooth' })
}

const offFailed = bus.on('noerd-validation-failed', (params: EventParams, event) => {
    if (!ownsChrome.value || !ownsEvent(event.sourceId)) {
        return
    }

    const raw = Array.isArray(params) ? params[0] : (params as Record<string, unknown>).tabs
    const tabs = Array.isArray(raw) ? raw.map(Number) : []
    errorTabs.value = tabs
    saveFailed.value = true

    if (tabs.length > 0 && !tabs.includes(Number(currentTab.value))) {
        currentTab.value = tabs[0]
    }

    void nextTick(revealFirstError)
})

const offPassed = bus.on('noerd-validation-passed', (_params, event) => {
    if (!ownsChrome.value || !ownsEvent(event.sourceId)) {
        return
    }
    errorTabs.value = []
    saveFailed.value = false
})

onBeforeUnmount(() => {
    offFailed()
    offPassed()
})

/**
 * Fields that write on blur (the currency field) hold the typed value only in
 * the DOM when the shortcut fires: blurring first queues their write ahead of
 * store().
 */
function commitFocusedField(): void {
    const active = document.activeElement as HTMLElement | null

    if (active && active !== document.body && root.value?.contains(active) && typeof active.blur === 'function') {
        active.blur()
    }
}

const shortcutsActive = computed(() => ownsChrome.value && !isNestedPage)

useShortcut(
    computed(() => page.value?.shortcuts?.save ?? null),
    () => {
        commitFocusedField()
        void screen.call('store')
    },
    { enabled: shortcutsActive, ignoreEditable: false },
)

useShortcut(
    computed(() => page.value?.shortcuts?.delete ?? null),
    () => {
        // Ctrl+Backspace deletes a word in a text field — never the record.
        if (isEditableElement(document.activeElement)) {
            return
        }
        if (window.confirm(page.value.deleteMessage)) {
            void screen.call('delete')
        }
    },
    { enabled: shortcutsActive, ignoreEditable: false },
)

const showActions = computed(() => props.detailActions && (page.value?.actions?.length ?? 0) > 0)
const hasFooter = computed(() => !!slots.footer)
</script>

<template>
    <div ref="root" :data-noerd-screen="screen.id" :data-noerd-page="embedded ? undefined : ''" :class="rootClass">
        <slot v-if="embedded" />
        <template v-else-if="page?.objectReadBlocked">
            <slot name="header" />
            <div class="flex min-h-0 flex-1 flex-col overflow-y-auto px-6 [--noerd-page-inset:1.5rem]">
                <ObjectAccessDenied />
            </div>
        </template>
        <template v-else>
            <slot name="header" />
            <slot name="table" />

            <div :class="bodyClass">
                <DetailActions v-if="showActions" :actions="page.actions" />
                <slot />
            </div>

            <div v-if="hasFooter" class="z-50 flex w-full border-t border-gray-300 px-8 py-4 pb-[max(1rem,env(safe-area-inset-bottom))]">
                <slot name="footer" />
            </div>
        </template>
    </div>
</template>
