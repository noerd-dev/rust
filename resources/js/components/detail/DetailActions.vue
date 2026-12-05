<script setup lang="ts">
import { computed } from 'vue'
import { useScreen } from '../../composables/useScreen'
import { conditionsHold } from '../../composables/useConditions'
import { useModal } from '../../composables/useModal'
import Icon from '../ui/Icon.vue'
import { actionClasses, objectArgs, type DetailAction } from './types'

/**
 * The YAML `actions:` bar above the form — modal
 * targets, links and component calls (resourceAction: included), with their
 * showIf conditions, confirmations and loading labels. A refused record
 * action is reported below the bar.
 */
const props = defineProps<{ actions: DetailAction[] }>()

const screen = useScreen()
const { modal, modalRoute } = useModal()

const visible = (action: DetailAction): boolean => conditionsHold(action.show, screen.state)

// When every action is conditional the bar follows them, so it never stays as an empty box.
const barVisible = computed(() => {
    if (props.actions.length === 0) {
        return false
    }
    if (props.actions.some((action) => action.show === null)) {
        return true
    }

    return props.actions.some(visible)
})

function run(action: DetailAction): void {
    if (action.modal) {
        const args = objectArgs(action.modal.arguments)
        if (action.modal.route) {
            modalRoute(action.modal.route, args, { fallbackComponent: action.modal.component })
        } else if (action.modal.component) {
            modal(action.modal.component, args)
        }

        return
    }

    if (!action.method) {
        return
    }
    if (action.confirm && !window.confirm(action.confirm)) {
        return
    }

    void screen.call(action.method, ...action.params)
}

const recordActionError = computed(() => screen.error('resourceAction'))
</script>

<template>
    <div v-if="actions.length > 0" v-show="barVisible" class="mb-6 flex flex-wrap items-center gap-2 rounded-lg border border-gray-200 bg-gray-50 px-3 py-2">
        <template v-for="(action, index) in actions" :key="index">
            <a
                v-if="action.url"
                v-show="visible(action)"
                :href="action.url"
                :target="action.newTab ? '_blank' : undefined"
                :rel="action.newTab ? 'noopener' : undefined"
                :class="actionClasses(action.buttonClasses)"
            >
                <Icon v-if="action.heroicon" :name="action.heroicon" class="h-4 w-4 text-gray-500" />
                {{ action.label }}
            </a>
            <button
                v-else
                v-show="visible(action)"
                type="button"
                :disabled="!action.modal && !!action.method && screen.isLoading(action.method)"
                :class="actionClasses(action.buttonClasses)"
                @click="run(action)"
            >
                <Icon v-if="action.heroicon" :name="action.heroicon" class="h-4 w-4 text-gray-500" />
                <template v-if="!action.modal && action.loading && action.method">
                    <span v-if="!screen.isLoading(action.method)">{{ action.label }}</span>
                    <span v-else>{{ action.loading }}</span>
                </template>
                <template v-else>{{ action.label }}</template>
            </button>
        </template>
    </div>
    <p v-if="recordActionError" class="-mt-4 mb-6 text-sm text-red-600">{{ recordActionError }}</p>
</template>
